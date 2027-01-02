//! # What it is
//!
//! A job queue in Postgres, like BullMQ. A job has a name and JSON data. A worker takes it, and ends it with a JSON result.
//!
//! # What it refuses
//!
//! **What a job means.** The crate reads no data and no result. An app builds its own rules on these functions.
//!
//! # What it exports
//!
//! | Function | What it does |
//! | --- | --- |
//! | `migrate` | It makes the tables |
//! | `add` | It adds jobs. A key that the queue has is not added again |
//! | `take` | It locks the next job for a worker, of the names that the worker can do. With `Which`, only the jobs whose data has a part that the app gives, or only those without it. When none waits, it asks the app for a job to make: see below. A lock that ended frees its job, or ends it after its last attempt |
//! | `queue_of` | It gives the queue of a lock, and holds nothing |
//! | `locked` | It reads the job of a lock, and holds its row until the end of the transaction |
//! | `set_data` | It changes the data of a job that a worker has |
//! | `complete`, `fail` | They end a lock: with the result, or with an error. A job that failed comes back, until the number of attempts that it has |
//! | `release` | It frees the job of a worker that was cancelled. This is no failure, and no attempt |
//! | `open`, `remove` | They list the jobs that have no end, and delete some of them, also those that a worker has |
//! | `after`, `completed`, `failed` | They list the jobs that came after a job, those that have a result, and those that ended with none, by a part of their data |
//! | `pause`, `resume` | They stop and start a group of jobs of a queue, also the jobs that come later |
//! | `pause_queue`, `resume_queue`, `is_paused` | The same for a full queue |
//! | `view` | What a page shows: the jobs in parts, their number in each state, and how fast they end. `job-queue-board` is such a page |
//!
//! Each function takes a connection, so an app can use more than one in its own transaction.
//!
//! # A job that is made when a worker asks
//!
//! Some work does not wait in a list: the app knows only when a worker asks if there is something to do. So `take` gets a
//! function of the app, the source. When no job waits, `take` asks it. It gives the job to make for this worker, or none. `take`
//! adds this job with its lock, so no other worker can take it, and from then on it is a job as each other one. A queue that is
//! paused asks no source. An app with no source gives `no_source`.

pub mod view;

use std::time::Duration;

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::migrate::{MigrateError, Migrator};
use sqlx::{PgConnection, PgPool};

/// A job to add.
pub struct NewJob {
    /// What kind of job it is.
    pub name: String,
    /// A queue has one job with a key.
    pub key: String,
    /// The jobs that `pause` stops together.
    pub group: String,
    /// A higher one comes first.
    pub priority: i32,
    /// A worker can take it this number of times. After the last one, a failure or the end of the lock ends it.
    pub most_attempts: i32,
    /// What the worker needs.
    pub data: Value,
}

/// A job of a queue.
#[derive(Debug)]
pub struct Job {
    /// Its number.
    pub id: i64,
    /// The name of its queue.
    pub queue: String,
    /// What kind of job it is.
    pub name: String,
    /// The jobs that `pause` stops together.
    pub group: String,
    /// What the worker needs.
    pub data: Value,
    /// The key of `locked`, `complete` and `fail`.
    pub lock_token: Option<String>,
    /// What `complete` got. A job that has no end, or that failed, has none.
    pub result: Option<Value>,
    /// When it ended.
    pub finished_at: Option<DateTime<Utc>>,
}

/// The jobs that a worker can have.
#[derive(Clone, Copy, Default)]
pub struct Which<'a> {
    /// Their names.
    pub names: &'a [&'a str],
    /// A part that their data has.
    pub has: Option<&'a Value>,
    /// A part that their data does not have: such a job is for another worker.
    pub has_not: Option<&'a Value>,
}

/// Makes the tables. They have a list of migrations of their own, so the app can have its own list too.
pub async fn migrate(database: &PgPool) -> Result<(), MigrateError> {
    let mut migrator: Migrator = sqlx::migrate!();
    migrator.dangerous_set_table_name("_job_queue_migrations");
    migrator.run(database).await
}

/// Adds the jobs whose key the queue does not have: the number of new ones.
pub async fn add(db: &mut PgConnection, queue: &str, jobs: &[NewJob]) -> sqlx::Result<u64> {
    let texts = |of: fn(&NewJob) -> &String| jobs.iter().map(of).cloned().collect::<Vec<_>>();
    let added = sqlx::query!(
        r#"INSERT INTO jobs (queue, name, key, "group", priority, most_attempts, data)
             SELECT $1, * FROM UNNEST($2::TEXT[], $3::TEXT[], $4::TEXT[], $5::INT[], $6::INT[], $7::JSONB[])
             ON CONFLICT DO NOTHING"#,
        queue,
        &texts(|job| &job.name),
        &texts(|job| &job.key),
        &texts(|job| &job.group),
        &jobs.iter().map(|job| job.priority).collect::<Vec<_>>(),
        &jobs.iter().map(|job| job.most_attempts).collect::<Vec<_>>(),
        &jobs.iter().map(|job| job.data.clone()).collect::<Vec<_>>(),
    )
    .execute(db)
    .await?;
    Ok(added.rows_affected())
}

/// The source of an app whose jobs all come from `add`.
pub async fn no_source(_: &mut PgConnection) -> sqlx::Result<Option<NewJob>> {
    Ok(None)
}

/// Locks the next job for `worker`, for the time `lock`. It is one of `which`, or the one that `source` gives when none of them waits.
///
/// The job of `source` needs a key that the queue never had, and a group that is not paused. If not, `take` adds nothing and gives none.
pub async fn take<E: From<sqlx::Error>>(
    db: &mut PgConnection,
    queue: &str,
    Which { names, has, has_not }: Which<'_>,
    worker: &str,
    lock: Duration,
    source: impl AsyncFnOnce(&mut PgConnection) -> Result<Option<NewJob>, E>,
) -> Result<Option<Job>, E> {
    close_lost(db, queue).await?;
    let (token, seconds) = (token()?, lock.as_secs_f64());
    let waiting = sqlx::query_as!(
        Job,
        r#"UPDATE jobs SET lock_token = $1, locked_by = $2, attempts = attempts + 1, taken_at = now(),
               locked_until = now() + make_interval(secs => $3)
             WHERE id = (
               SELECT id FROM jobs AS job
                 WHERE queue = $4 AND name = ANY($5) AND finished_at IS NULL
                   AND (locked_until IS NULL OR locked_until <= now())
                   AND ($6::JSONB IS NULL OR NOT data @> $6)
                   AND ($7::JSONB IS NULL OR data @> $7)
                   AND NOT EXISTS (SELECT FROM paused_queues AS paused WHERE paused.queue = job.queue)
                   AND NOT EXISTS (
                     SELECT FROM paused_groups AS paused
                       WHERE paused.queue = job.queue AND paused."group" = job."group")
                 ORDER BY priority DESC, id LIMIT 1 FOR UPDATE SKIP LOCKED)
             RETURNING id, queue, name, "group", data, lock_token, result, finished_at"#,
        token,
        worker,
        seconds,
        queue,
        names as &[&str],
        has_not,
        has,
    )
    .fetch_optional(&mut *db)
    .await?;
    if waiting.is_some() || is_paused(db, queue).await? {
        return Ok(waiting);
    }
    let Some(new) = source(&mut *db).await? else { return Ok(None) };
    let made = sqlx::query_as!(
        Job,
        r#"INSERT INTO jobs (queue, name, key, "group", priority, most_attempts, data,
               lock_token, locked_by, attempts, taken_at, locked_until)
             SELECT $1, $2, $3, $4, $5, $6, $7, $8, $9, 1, now(), now() + make_interval(secs => $10)
               WHERE NOT EXISTS (SELECT FROM paused_groups AS paused WHERE paused.queue = $1 AND paused."group" = $4)
             ON CONFLICT DO NOTHING
             RETURNING id, queue, name, "group", data, lock_token, result, finished_at"#,
        queue,
        new.name,
        new.key,
        new.group,
        new.priority,
        new.most_attempts,
        new.data,
        token,
        worker,
        seconds,
    );
    Ok(made.fetch_optional(db).await?)
}

/// Ends the jobs whose last lock ended.
async fn close_lost(db: &mut PgConnection, queue: &str) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE jobs SET finished_at = locked_until, lock_token = NULL, error = 'The lock ended, and it was the last attempt.'
           WHERE queue = $1 AND finished_at IS NULL AND locked_until <= now() AND attempts >= most_attempts",
        queue,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// The queue of the open job of a lock. It locks no row, so the app can hold rows of its own before `locked`.
pub async fn queue_of(db: &mut PgConnection, token: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar!(
        "SELECT queue FROM jobs WHERE lock_token = $1 AND finished_at IS NULL",
        token,
    )
    .fetch_optional(db)
    .await
}

/// The open job of a lock. A lock that ended is still good until another worker takes the job, or until a `take` closes it.
pub async fn locked(db: &mut PgConnection, token: &str) -> sqlx::Result<Option<Job>> {
    sqlx::query_as!(
        Job,
        r#"SELECT id, queue, name, "group", data, lock_token, result, finished_at
             FROM jobs WHERE lock_token = $1 AND finished_at IS NULL FOR UPDATE"#,
        token,
    )
    .fetch_optional(db)
    .await
}

/// Changes the data of the open job of a lock.
pub async fn set_data(db: &mut PgConnection, token: &str, data: &Value) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE jobs SET data = $2 WHERE lock_token = $1 AND finished_at IS NULL",
        token,
        data,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Ends a job with its result. `false`: no open job has this lock.
pub async fn complete(db: &mut PgConnection, token: &str, result: &Value) -> sqlx::Result<bool> {
    let ended = sqlx::query!(
        "UPDATE jobs SET finished_at = now(), result = $2, error = NULL
           WHERE lock_token = $1 AND finished_at IS NULL",
        token,
        result,
    );
    Ok(ended.execute(db).await?.rows_affected() > 0)
}

/// Gives a job back with the reason. `false`: no open job has this lock.
pub async fn fail(db: &mut PgConnection, token: &str, error: &str) -> sqlx::Result<bool> {
    let ended = sqlx::query!(
        "UPDATE jobs SET lock_token = NULL, locked_until = NULL, error = $2,
             finished_at = CASE WHEN attempts >= most_attempts THEN now() END
           WHERE lock_token = $1 AND finished_at IS NULL",
        token,
        error,
    );
    Ok(ended.execute(db).await?.rows_affected() > 0)
}

/// Frees the job `id`, whose worker was cancelled: its lock ends, and this attempt does not count. `None`: no worker has it.
pub async fn release(db: &mut PgConnection, queue: &str, id: i64) -> sqlx::Result<Option<Job>> {
    sqlx::query_as!(
        Job,
        r#"UPDATE jobs SET lock_token = NULL, locked_until = NULL, attempts = attempts - 1
             WHERE queue = $1 AND id = $2 AND finished_at IS NULL AND locked_until > now()
             RETURNING id, queue, name, "group", data, lock_token, result, finished_at"#,
        queue,
        id,
    )
    .fetch_optional(db)
    .await
}

/// The jobs with one of these names that have no end: those that wait, the paused ones, and those that a worker has.
pub async fn open(db: &mut PgConnection, queue: &str, names: &[&str]) -> sqlx::Result<Vec<Job>> {
    sqlx::query_as!(
        Job,
        r#"SELECT id, queue, name, "group", data, lock_token, result, finished_at
             FROM jobs WHERE queue = $1 AND name = ANY($2) AND job_ended_at(jobs) IS NULL ORDER BY id"#,
        queue,
        names as &[&str],
    )
    .fetch_all(db)
    .await
}

/// The jobs with this name that came after the job `id`, that did not fail, and whose data has all of `part`. The newest one is the last.
///
/// It holds their rows until the end of the transaction: a worker that ends one of them at the same moment is before or after you.
pub async fn after(
    db: &mut PgConnection,
    queue: &str,
    id: i64,
    name: &str,
    part: &Value,
) -> sqlx::Result<Vec<Job>> {
    sqlx::query_as!(
        Job,
        r#"SELECT id, queue, name, "group", data, lock_token, result, finished_at
             FROM jobs WHERE queue = $1 AND id > $2 AND name = $3 AND data @> $4
               AND (job_ended_at(jobs) IS NULL OR result IS NOT NULL)
             ORDER BY id FOR UPDATE"#,
        queue,
        id,
        name,
        part,
    )
    .fetch_all(db)
    .await
}

/// The jobs with one of these names that have a result, and whose data has all of `part`. The newest one is the last.
pub async fn completed(
    db: &mut PgConnection,
    queue: &str,
    names: &[&str],
    part: &Value,
) -> sqlx::Result<Vec<Job>> {
    sqlx::query_as!(
        Job,
        r#"SELECT id, queue, name, "group", data, lock_token, result, finished_at
             FROM jobs WHERE queue = $1 AND name = ANY($2) AND data @> $3 AND result IS NOT NULL
             ORDER BY id"#,
        queue,
        names as &[&str],
        part,
    )
    .fetch_all(db)
    .await
}

/// The jobs with one of these names that ended with no result, and whose data has all of `part`. The newest one is the last.
pub async fn failed(
    db: &mut PgConnection,
    queue: &str,
    names: &[&str],
    part: &Value,
) -> sqlx::Result<Vec<Job>> {
    sqlx::query_as!(
        Job,
        r#"SELECT id, queue, name, "group", data, lock_token, result, finished_at
             FROM jobs WHERE queue = $1 AND name = ANY($2) AND data @> $3 AND result IS NULL AND job_ended_at(jobs) IS NOT NULL
             ORDER BY id"#,
        queue,
        names as &[&str],
        part,
    )
    .fetch_all(db)
    .await
}

/// Deletes the jobs `ids` that have no end: their number. The lock of a worker that has one is then no good. Their keys can come again.
pub async fn remove(db: &mut PgConnection, ids: &[i64]) -> sqlx::Result<u64> {
    let removed = sqlx::query!("DELETE FROM jobs WHERE id = ANY($1) AND finished_at IS NULL", ids,);
    Ok(removed.execute(db).await?.rows_affected())
}

/// Stops a group: `take` gives none of its jobs.
pub async fn pause(db: &mut PgConnection, queue: &str, group: &str) -> sqlx::Result<()> {
    sqlx::query!(
        r#"INSERT INTO paused_groups (queue, "group") VALUES ($1, $2) ON CONFLICT DO NOTHING"#,
        queue,
        group,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Starts a group that `pause` stopped.
pub async fn resume(db: &mut PgConnection, queue: &str, group: &str) -> sqlx::Result<()> {
    sqlx::query!(r#"DELETE FROM paused_groups WHERE queue = $1 AND "group" = $2"#, queue, group)
        .execute(db)
        .await?;
    Ok(())
}

/// Stops a full queue: `take` gives none of its jobs. A worker that has a job can end it. A pause of a group stays as it is.
pub async fn pause_queue(db: &mut PgConnection, queue: &str) -> sqlx::Result<()> {
    sqlx::query!("INSERT INTO paused_queues (queue) VALUES ($1) ON CONFLICT DO NOTHING", queue)
        .execute(db)
        .await?;
    Ok(())
}

/// Starts a queue that `pause_queue` stopped.
pub async fn resume_queue(db: &mut PgConnection, queue: &str) -> sqlx::Result<()> {
    sqlx::query!("DELETE FROM paused_queues WHERE queue = $1", queue).execute(db).await?;
    Ok(())
}

/// If `pause_queue` stopped the queue.
pub async fn is_paused(db: &mut PgConnection, queue: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT FROM paused_queues WHERE queue = $1) AS "is_paused!""#,
        queue,
    )
    .fetch_one(db)
    .await
}

/// 32 random bytes in hexadecimal.
fn token() -> sqlx::Result<String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| sqlx::Error::Io(error.into()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

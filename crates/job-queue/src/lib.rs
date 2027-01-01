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
//! | `replace` | It puts a new job in the place of one that waits, with the same number |
//! | `take` | It locks the next job for a worker. A lock that ended frees its job |
//! | `locked` | It reads the job of a lock, and holds its row until the end of the transaction |
//! | `set_data` | It changes the data of a job that a worker has |
//! | `complete`, `fail` | They end a lock: with the result, or with an error. A job that failed comes back, until `MOST_FAILURES` attempts |
//! | `release` | It frees the job of a worker that was cancelled. This is no failure, and no attempt |
//! | `open`, `remove` | They list the jobs that have no end, and delete those that no worker has |
//! | `after`, `completed` | They list the jobs that came after a job, and those that have a result, by a part of their data |
//! | `pause`, `resume` | They stop and start a group of jobs of a queue, also the jobs that come later |
//! | `pause_queue`, `resume_queue`, `is_paused` | The same for a full queue |
//! | `view` | What a page shows: the jobs in parts, their number in each state, and how fast they end. `job-queue-board` is such a page |
//!
//! Each function takes a connection, so an app can use more than one in its own transaction.

pub mod view;

use std::time::Duration;

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::migrate::{MigrateError, Migrator};
use sqlx::{PgConnection, PgPool};

/// A job that fails at this attempt, or at a later one, does not come back.
pub const MOST_FAILURES: i32 = 3;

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
    /// When it came to the queue: for a job that took the place of another one, the time of `replace`.
    pub added_at: DateTime<Utc>,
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
        r#"INSERT INTO jobs (queue, name, key, "group", priority, data)
             SELECT $1, * FROM UNNEST($2::TEXT[], $3::TEXT[], $4::TEXT[], $5::INT[], $6::JSONB[])
             ON CONFLICT DO NOTHING"#,
        queue,
        &texts(|job| &job.name),
        &texts(|job| &job.key),
        &texts(|job| &job.group),
        &jobs.iter().map(|job| job.priority).collect::<Vec<_>>(),
        &jobs.iter().map(|job| job.data.clone()).collect::<Vec<_>>(),
    )
    .execute(db)
    .await?;
    Ok(added.rows_affected())
}

/// Puts a new job in the place of the job `id`, which keeps its number and its turn. Its time is that of now.
///
/// `false`, and no change: a worker has that job, it has an end, or the queue has the new key.
pub async fn replace(
    db: &mut PgConnection,
    queue: &str,
    id: i64,
    new: &NewJob,
) -> sqlx::Result<bool> {
    // A worker that lost its lock must not end the new job.
    let replaced = sqlx::query!(
        r#"UPDATE jobs SET name = $3, key = $4, "group" = $5, priority = $6, data = $7, attempts = 0, error = NULL,
               lock_token = NULL, locked_by = NULL, locked_until = NULL, taken_at = NULL, added_at = now()
             WHERE queue = $1 AND id = $2 AND finished_at IS NULL
               AND (locked_until IS NULL OR locked_until <= now())
               AND NOT EXISTS (SELECT FROM jobs AS other WHERE other.queue = $1 AND other.key = $4)"#,
        queue,
        id,
        new.name,
        new.key,
        new.group,
        new.priority,
        new.data,
    );
    Ok(replaced.execute(db).await?.rows_affected() > 0)
}

/// Locks the next job for `worker`, for the time `lock`. With a `name`, only a job with it.
pub async fn take(
    db: &mut PgConnection,
    queue: &str,
    name: Option<&str>,
    worker: &str,
    lock: Duration,
) -> sqlx::Result<Option<Job>> {
    sqlx::query_as!(
        Job,
        r#"UPDATE jobs SET lock_token = $1, locked_by = $2, attempts = attempts + 1, taken_at = now(),
               locked_until = now() + make_interval(secs => $3)
             WHERE id = (
               SELECT id FROM jobs AS job
                 WHERE queue = $4 AND name = COALESCE($5, name) AND finished_at IS NULL
                   AND (locked_until IS NULL OR locked_until <= now())
                   AND NOT EXISTS (SELECT FROM paused_queues AS paused WHERE paused.queue = job.queue)
                   AND NOT EXISTS (
                     SELECT FROM paused_groups AS paused
                       WHERE paused.queue = job.queue AND paused."group" = job."group")
                 ORDER BY priority DESC, id LIMIT 1 FOR UPDATE SKIP LOCKED)
             RETURNING id, queue, name, "group", data, lock_token, result, added_at"#,
        token()?,
        worker,
        lock.as_secs_f64(),
        queue,
        name,
    )
    .fetch_optional(db)
    .await
}

/// The open job of a lock. A lock that ended is still good until another worker takes the job.
pub async fn locked(db: &mut PgConnection, token: &str) -> sqlx::Result<Option<Job>> {
    sqlx::query_as!(
        Job,
        r#"SELECT id, queue, name, "group", data, lock_token, result, added_at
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
             finished_at = CASE WHEN attempts >= $3 THEN now() END
           WHERE lock_token = $1 AND finished_at IS NULL",
        token,
        error,
        MOST_FAILURES,
    );
    Ok(ended.execute(db).await?.rows_affected() > 0)
}

/// Frees the job `id`, whose worker was cancelled: its lock ends, and this attempt does not count. `false`: no worker has it.
pub async fn release(db: &mut PgConnection, queue: &str, id: i64) -> sqlx::Result<bool> {
    let freed = sqlx::query!(
        "UPDATE jobs SET lock_token = NULL, locked_until = NULL, attempts = attempts - 1
           WHERE queue = $1 AND id = $2 AND finished_at IS NULL AND locked_until > now()",
        queue,
        id,
    );
    Ok(freed.execute(db).await?.rows_affected() > 0)
}

/// The jobs with this name that have no end: those that wait, the paused ones, and those that a worker has.
pub async fn open(db: &mut PgConnection, queue: &str, name: &str) -> sqlx::Result<Vec<Job>> {
    sqlx::query_as!(
        Job,
        r#"SELECT id, queue, name, "group", data, lock_token, result, added_at
             FROM jobs WHERE queue = $1 AND name = $2 AND finished_at IS NULL ORDER BY id"#,
        queue,
        name,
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
        r#"SELECT id, queue, name, "group", data, lock_token, result, added_at
             FROM jobs WHERE queue = $1 AND id > $2 AND name = $3 AND data @> $4
               AND (finished_at IS NULL OR result IS NOT NULL)
             ORDER BY id FOR UPDATE"#,
        queue,
        id,
        name,
        part,
    )
    .fetch_all(db)
    .await
}

/// The jobs with this name that have a result, and whose data has all of `part`. The newest one is the last.
pub async fn completed(
    db: &mut PgConnection,
    queue: &str,
    name: &str,
    part: &Value,
) -> sqlx::Result<Vec<Job>> {
    sqlx::query_as!(
        Job,
        r#"SELECT id, queue, name, "group", data, lock_token, result, added_at
             FROM jobs WHERE queue = $1 AND name = $2 AND data @> $3 AND result IS NOT NULL
             ORDER BY id"#,
        queue,
        name,
        part,
    )
    .fetch_all(db)
    .await
}

/// Deletes the jobs `ids` that no worker has: their number. Their keys can come again.
pub async fn remove(db: &mut PgConnection, ids: &[i64]) -> sqlx::Result<u64> {
    let removed = sqlx::query!(
        "DELETE FROM jobs WHERE id = ANY($1) AND finished_at IS NULL
           AND (locked_until IS NULL OR locked_until <= now())",
        ids,
    );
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

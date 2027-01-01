//! What a page shows of the queues. It changes nothing, and never gives the token of a lock.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::PgConnection;

/// Where a job is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    /// A worker has it.
    Active,
    /// The next `take` can give it.
    Waiting,
    /// Its queue or its group is stopped.
    Paused,
    /// It ended with a result.
    Completed,
    /// It ended with no result, after its last attempt.
    Failed,
}

impl State {
    /// Each one, in the order of a page.
    pub const ALL: [Self; 5] =
        [Self::Active, Self::Waiting, Self::Paused, Self::Completed, Self::Failed];

    /// Its name in the database and in a URL.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Waiting => "waiting",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }

    /// The state with this name.
    pub fn of(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.name() == name)
    }
}

impl From<String> for State {
    fn from(name: String) -> Self {
        Self::of(&name).expect("job_state of the database gives only these names")
    }
}

/// The jobs to look at. `None` is no filter.
#[derive(Clone, Debug, Default)]
pub struct Filter {
    /// Only this queue.
    pub queue: Option<String>,
    /// Only the jobs with this name.
    pub name: Option<String>,
    /// Only the jobs that have this text: in the key, the data, the result, the error or the worker.
    pub find: Option<String>,
}

/// A job with all that a person can see.
#[derive(Debug)]
pub struct JobView {
    /// Its number.
    pub id: i64,
    /// The name of its queue.
    pub queue: String,
    /// What kind of job it is.
    pub name: String,
    /// Its key.
    pub key: String,
    /// The jobs that `pause` stops together.
    pub group: String,
    /// A higher one comes first.
    pub priority: i32,
    /// Where it is now.
    pub state: State,
    /// What the worker needs.
    pub data: Value,
    /// The result of a complete job.
    pub result: Option<Value>,
    /// Why the last attempt failed.
    pub error: Option<String>,
    /// How many times a worker took it.
    pub attempts: i32,
    /// The worker that took it last.
    pub locked_by: Option<String>,
    /// The end of the lock.
    pub locked_until: Option<DateTime<Utc>>,
    /// When it came.
    pub added_at: DateTime<Utc>,
    /// When a worker took it last.
    pub taken_at: Option<DateTime<Utc>>,
    /// When it ended.
    pub finished_at: Option<DateTime<Utc>>,
}

/// A queue, and if it is stopped.
pub struct Queue {
    /// Its name.
    pub name: String,
    /// If `pause_queue` stopped it.
    pub is_paused: bool,
}

/// The names that a filter can have.
pub struct Kind {
    /// The queue.
    pub queue: String,
    /// A name that a job of the queue has.
    pub name: String,
}

/// How fast the jobs end.
pub struct Speed {
    /// The jobs that ended in the last `recent_seconds`, which are at most 15 minutes.
    pub recent: i64,
    /// The time since the first of them started.
    pub recent_seconds: Option<f64>,
    /// Half of the jobs that completed in the last day ran for less than this.
    pub median_seconds: Option<f64>,
    /// 95 % of them ran for less than this.
    pub slow_seconds: Option<f64>,
    /// How long the oldest job waits.
    pub oldest_waiting_seconds: Option<f64>,
}

impl Speed {
    /// The jobs that end in a second now. `None`: none ended in the last 15 minutes.
    pub fn per_second(&self) -> Option<f64> {
        let seconds = self.recent_seconds?;
        #[expect(clippy::cast_precision_loss, reason = "a number of jobs is small")]
        (self.recent > 0).then(|| self.recent as f64 / seconds.max(1.0))
    }
}

/// The jobs that ended in five minutes.
pub struct Ended {
    /// The start of the five minutes.
    pub from: DateTime<Utc>,
    /// Those with a result.
    pub completed: i64,
    /// Those with no result.
    pub failed: i64,
}

/// Each queue and name.
pub async fn kinds(db: &mut PgConnection) -> sqlx::Result<Vec<Kind>> {
    sqlx::query_as!(Kind, "SELECT DISTINCT queue, name FROM jobs ORDER BY queue, name")
        .fetch_all(db)
        .await
}

/// The queues that have a job. With a queue in the filter: only this one, also with no job, because a person can stop it before the first one.
pub async fn queues(db: &mut PgConnection, filter: &Filter) -> sqlx::Result<Vec<Queue>> {
    sqlx::query_as!(
        Queue,
        r#"SELECT queue AS "name!", EXISTS (SELECT FROM paused_queues AS paused WHERE paused.queue = jobs.queue) AS "is_paused!"
             FROM (SELECT queue FROM jobs WHERE $1::TEXT IS NULL UNION SELECT $1 WHERE $1 IS NOT NULL) AS jobs ORDER BY queue"#,
        filter.queue.as_deref(),
    )
    .fetch_all(db)
    .await
}

/// The number of jobs in each state that has one.
pub async fn counts(db: &mut PgConnection, filter: &Filter) -> sqlx::Result<Vec<(State, i64)>> {
    let rows = sqlx::query!(
        r#"SELECT job_state(jobs) AS "state!", count(*) AS "count!" FROM jobs WHERE job_matches(jobs, $1, $2, $3) GROUP BY 1"#,
        filter.queue.as_deref(),
        filter.name.as_deref(),
        filter.find.as_deref(),
    );
    Ok(rows.fetch_all(db).await?.into_iter().map(|row| (row.state.into(), row.count)).collect())
}

/// A part of the jobs: the active ones, then the others in the order of `take`, then those that ended last.
pub async fn jobs(
    db: &mut PgConnection,
    filter: &Filter,
    state: Option<State>,
    skip: i64,
    most: i64,
) -> sqlx::Result<Vec<JobView>> {
    sqlx::query_as!(
        JobView,
        r#"SELECT id, queue, name, key, "group", priority, job_state(jobs) AS "state!", data, result, error, attempts,
               locked_by, locked_until, added_at, taken_at, job_ended_at(jobs) AS finished_at
             FROM jobs WHERE job_matches(jobs, $1, $2, $3) AND ($4::TEXT IS NULL OR job_state(jobs) = $4)
             ORDER BY job_ended_at(jobs) DESC NULLS FIRST, COALESCE(locked_until > now(), false) DESC, priority DESC, id
             OFFSET $5 LIMIT $6"#,
        filter.queue.as_deref(),
        filter.name.as_deref(),
        filter.find.as_deref(),
        state.map(State::name),
        skip,
        most,
    )
    .fetch_all(db)
    .await
}

/// The job with this number.
pub async fn job(db: &mut PgConnection, id: i64) -> sqlx::Result<Option<JobView>> {
    sqlx::query_as!(
        JobView,
        r#"SELECT id, queue, name, key, "group", priority, job_state(jobs) AS "state!", data, result, error, attempts,
               locked_by, locked_until, added_at, taken_at, job_ended_at(jobs) AS finished_at
             FROM jobs WHERE id = $1"#,
        id,
    )
    .fetch_optional(db)
    .await
}

/// How fast the jobs of the filter end.
pub async fn speed(db: &mut PgConnection, filter: &Filter) -> sqlx::Result<Speed> {
    sqlx::query_as!(
        Speed,
        r#"SELECT count(*) FILTER (WHERE finished_at > now() - INTERVAL '15 minutes') AS "recent!",
               LEAST(900, EXTRACT(EPOCH FROM now() - min(COALESCE(taken_at, finished_at))
                 FILTER (WHERE finished_at > now() - INTERVAL '15 minutes')))::FLOAT8 AS recent_seconds,
               percentile_cont(0.5) WITHIN GROUP (ORDER BY EXTRACT(EPOCH FROM finished_at - taken_at)::FLOAT8)
                 FILTER (WHERE result IS NOT NULL AND finished_at > now() - INTERVAL '1 day') AS median_seconds,
               percentile_cont(0.95) WITHIN GROUP (ORDER BY EXTRACT(EPOCH FROM finished_at - taken_at)::FLOAT8)
                 FILTER (WHERE result IS NOT NULL AND finished_at > now() - INTERVAL '1 day') AS slow_seconds,
               EXTRACT(EPOCH FROM now() - min(added_at) FILTER (WHERE job_state(jobs) = 'waiting'))::FLOAT8 AS oldest_waiting_seconds
             FROM jobs WHERE job_matches(jobs, $1, $2, $3)"#,
        filter.queue.as_deref(),
        filter.name.as_deref(),
        filter.find.as_deref(),
    )
    .fetch_one(db)
    .await
}

/// The jobs that ended in each five minutes of the last two hours, the oldest first.
pub async fn ended(db: &mut PgConnection, filter: &Filter) -> sqlx::Result<Vec<Ended>> {
    sqlx::query_as!(
        Ended,
        r#"WITH slots AS (
             SELECT generate_series(now_slot - INTERVAL '115 minutes', now_slot, INTERVAL '5 minutes') AS slot
               FROM date_bin('5 minutes', now(), TIMESTAMPTZ '2000-01-01') AS now_slot)
           SELECT slot AS "from!", count(id) FILTER (WHERE result IS NOT NULL) AS "completed!",
               count(id) FILTER (WHERE result IS NULL) AS "failed!"
             FROM slots LEFT JOIN jobs ON finished_at >= slot AND finished_at < slot + INTERVAL '5 minutes'
               AND job_matches(jobs, $1, $2, $3)
             GROUP BY slot ORDER BY slot"#,
        filter.queue.as_deref(),
        filter.name.as_deref(),
        filter.find.as_deref(),
    )
    .fetch_all(db)
    .await
}

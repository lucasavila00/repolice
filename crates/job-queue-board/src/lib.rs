//! # What it is
//!
//! The data of a page of `job-queue`, like Bull Board: the jobs of each queue, how fast they end, and the JSON of each one.
//! The React components of `packages/repolice-web/src/board` draw it.
//!
//! # What it refuses
//!
//! - **What a job means.** It knows a queue, a name, a state and JSON. An app that wants its own words makes its own page.
//! - **A change.** It only reads. The app stops and starts a queue, with `pause_queue` and `resume_queue` of `job-queue`.
//! - **The sign-in and the routes.** The app decides who sees the page.
//!
//! # What it exports
//!
//! | Item | What it does |
//! | --- | --- |
//! | `board` | The list: the filters, the numbers, the jobs that ended in the last two hours, and one part of the jobs. `Look` is its query string |
//! | `job` | One job with its times, its data and its result |
//!
//! Each type has its TypeScript (`ts-rs`).
mod json;

use chrono::{DateTime, Utc};
use job_queue::view::{self, Filter, JobView};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;
use ts_rs::TS;

/// The jobs of one part.
const MOST: i64 = 50;

/// What the person looks at: the query string of the list. An absent or empty one is no filter.
#[derive(Clone, Default, Deserialize, Serialize, TS)]
#[ts(optional_fields = nullable)]
pub struct Look {
    /// Only this queue.
    pub queue: Option<String>,
    /// Only the jobs with this name.
    pub name: Option<String>,
    /// Only the jobs in this state.
    pub state: Option<State>,
    /// Only the jobs that have this text.
    pub find: Option<String>,
    /// The part of the list: the first one is 1.
    pub page: Option<i64>,
}

impl Look {
    fn filter(&self) -> Filter {
        let some = |text: &Option<String>| {
            text.as_deref().map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned)
        };
        Filter { queue: some(&self.queue), name: some(&self.name), find: some(&self.find) }
    }
}

/// Where a job is: `State` of `job-queue`, in JSON.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[expect(missing_docs, reason = "job-queue says what each one is")]
pub enum State {
    Active,
    Waiting,
    Paused,
    Completed,
    Failed,
}

impl From<view::State> for State {
    fn from(state: view::State) -> Self {
        match state {
            view::State::Active => Self::Active,
            view::State::Waiting => Self::Waiting,
            view::State::Paused => Self::Paused,
            view::State::Completed => Self::Completed,
            view::State::Failed => Self::Failed,
        }
    }
}

impl From<State> for view::State {
    fn from(state: State) -> Self {
        match state {
            State::Active => Self::Active,
            State::Waiting => Self::Waiting,
            State::Paused => Self::Paused,
            State::Completed => Self::Completed,
            State::Failed => Self::Failed,
        }
    }
}

macro_rules! data {
    ($($type:item)*) => {
        $(
            #[derive(Debug, Serialize, TS)]
            #[serde(rename_all = "camelCase")]
            $type
        )*
    };
}

data! {
    /// The list.
    pub struct Board {
        /// The time of the numbers.
        #[ts(type = "string")]
        pub now: DateTime<Utc>,
        /// The queues of the filter.
        pub queues: Vec<Queue>,
        /// The names of all the queues, for the filter.
        pub queue_names: Vec<String>,
        /// The names of the jobs of the queue, for the filter.
        pub job_names: Vec<String>,
        /// The number of jobs in each state.
        pub counts: Vec<Count>,
        /// How fast the jobs end.
        pub speed: Speed,
        /// The jobs that ended in each five minutes of the last two hours, the oldest first.
        pub ended: Vec<Ended>,
        /// The part of the list. A part after the end is the last one.
        pub page: i64,
        /// The most jobs of a part.
        pub page_size: i64,
        /// The jobs of the part.
        pub jobs: Vec<Row>,
    }

    /// A queue, and if it is stopped.
    pub struct Queue {
        /// Its name.
        pub name: String,
        /// If a person stopped it.
        pub is_paused: bool,
    }

    /// The jobs in a state.
    pub struct Count {
        /// The state.
        pub state: State,
        /// How many.
        pub count: i64,
    }

    /// How fast the jobs end.
    pub struct Speed {
        /// The jobs that end in a second now. `None`: none ended in the last 15 minutes.
        pub per_second: Option<f64>,
        /// Half of the jobs that completed in the last day ran for less than this.
        pub median_seconds: Option<f64>,
        /// 95 % of them ran for less than this.
        pub slow_seconds: Option<f64>,
        /// How long the oldest job waits.
        pub oldest_waiting_seconds: Option<f64>,
    }

    /// The jobs that ended in five minutes.
    pub struct Ended {
        /// The start of the five minutes.
        #[ts(type = "string")]
        pub from: DateTime<Utc>,
        /// Those with a result.
        pub completed: i64,
        /// Those with no result.
        pub failed: i64,
    }

    /// A job in the list.
    pub struct Row {
        /// Its number.
        pub id: i64,
        /// The name of its queue.
        pub queue: String,
        /// What kind of job it is.
        pub name: String,
        /// Where it is.
        pub state: State,
        /// The start of its data, in one line.
        pub data: String,
        /// Why the last attempt failed.
        pub error: Option<String>,
        /// The worker that took it last.
        pub worker: Option<String>,
        /// How many times a worker took it.
        pub attempts: i32,
        /// When it came.
        #[ts(type = "string")]
        pub added_at: DateTime<Utc>,
        /// When a worker took it last.
        #[ts(type = "string | null")]
        pub taken_at: Option<DateTime<Utc>>,
        /// When it ended.
        #[ts(type = "string | null")]
        pub finished_at: Option<DateTime<Utc>>,
    }

    /// One job. It never has the token of the lock: who has the token can end the job.
    pub struct Job {
        /// What the list has of it too.
        pub row: Row,
        /// Its key.
        pub key: String,
        /// The jobs that `pause` stops together.
        pub group: String,
        /// A higher one comes first.
        pub priority: i32,
        /// The end of the lock of an active job.
        #[ts(type = "string | null")]
        pub locked_until: Option<DateTime<Utc>>,
        /// What the worker needs.
        #[ts(type = "unknown")]
        pub data: Value,
        /// If it has a result. The result can be `null`.
        pub has_result: bool,
        /// The result of a complete job.
        #[ts(type = "unknown")]
        pub result: Value,
        /// The time of the answer.
        #[ts(type = "string")]
        pub now: DateTime<Utc>,
    }
}

impl From<&JobView> for Row {
    fn from(job: &JobView) -> Self {
        Self {
            id: job.id,
            queue: job.queue.clone(),
            name: job.name.clone(),
            state: job.state.into(),
            data: json::line(&job.data),
            error: job.error.clone(),
            worker: job.locked_by.clone(),
            attempts: job.attempts,
            added_at: job.added_at,
            taken_at: job.taken_at,
            finished_at: job.finished_at,
        }
    }
}

/// The list.
pub async fn board(db: &mut PgConnection, look: &Look) -> sqlx::Result<Board> {
    let filter = look.filter();
    let found = view::counts(db, &filter).await?;
    let counts = view::State::ALL.map(|state| Count {
        state: state.into(),
        count: found.iter().find(|(of, _)| *of == state).map_or(0, |(_, count)| *count),
    });
    let shown: i64 = counts
        .iter()
        .filter(|count| look.state.is_none_or(|state| state == count.state))
        .map(|count| count.count)
        .sum();
    let pages = (shown + MOST - 1) / MOST;
    let page = look.page.unwrap_or(1).clamp(1, pages.max(1));
    let state = look.state.map(Into::into);
    let jobs = view::jobs(db, &filter, state, (page - 1) * MOST, MOST).await?;
    let speed = view::speed(db, &filter).await?;
    let ended = view::ended(db, &filter).await?;
    let queues = view::queues(db, &filter).await?;
    let kinds = view::kinds(db).await?;
    let mut queue_names: Vec<_> = kinds.iter().map(|kind| kind.queue.clone()).collect();
    queue_names.dedup();
    let in_queue = |kind: &view::Kind| filter.queue.as_ref().is_none_or(|one| *one == kind.queue);
    let mut job_names: Vec<_> = kinds.into_iter().filter(in_queue).map(|kind| kind.name).collect();
    job_names.sort_unstable();
    job_names.dedup();
    Ok(Board {
        now: Utc::now(),
        queues: queues
            .into_iter()
            .map(|view::Queue { name, is_paused }| Queue { name, is_paused })
            .collect(),
        queue_names,
        job_names,
        counts: counts.into(),
        speed: Speed {
            per_second: speed.per_second(),
            median_seconds: speed.median_seconds,
            slow_seconds: speed.slow_seconds,
            oldest_waiting_seconds: speed.oldest_waiting_seconds,
        },
        ended: ended
            .into_iter()
            .map(|view::Ended { from, completed, failed }| Ended { from, completed, failed })
            .collect(),
        page,
        page_size: MOST,
        jobs: jobs.iter().map(Row::from).collect(),
    })
}

/// One job. `None`: no job has this number.
pub async fn job(db: &mut PgConnection, id: i64) -> sqlx::Result<Option<Job>> {
    let Some(job) = view::job(db, id).await? else { return Ok(None) };
    let row = Row::from(&job);
    Ok(Some(Job {
        locked_until: job.locked_until.filter(|_| row.state == State::Active),
        row,
        key: job.key,
        group: job.group,
        priority: job.priority,
        data: job.data,
        has_result: job.result.is_some(),
        result: job.result.unwrap_or_default(),
        now: Utc::now(),
    }))
}

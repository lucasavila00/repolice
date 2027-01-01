//! The tasks of repolice, built on `job-queue`: a repository is a queue, and a task is a job.
//!
//! | Job | Its data | What its end does |
//! | --- | --- | --- |
//! | `suspect` | `Task` with no reports | Its places become initial reports. The open reports become a `review` job |
//! | `review`, for a cheap model | `Task` with the ids of its reports | The first one adds a second one, which does not show the first answer. When the two agree on a report, it is right, wrong or closed. The others become a `decide` job |
//! | `decide`, for a strong model | `Task` with the reports on which the two reviews do not agree | Each report is right, wrong or closed |
//!
//! The server reads no code. Who pushes finds what changed, and the answer is checked only for its form.

use std::mem::discriminant;
use std::time::Duration;

use job_queue::{Job, NewJob};
use repolice_core::{Check, Checks};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};

use crate::answer::Failure;

/// An AI has a task for this time.
const LOCK: Duration = Duration::from_secs(2 * 3600);
const SAVED: &str = "Saved.";
const OLD: &str = "Your task has its end, but the rule or the package changed while you did it. A newer task does the check again, so your answer changed no report.";
const NO_TICKET: &str = "No open task has this ticket: it has an end, or it went back to the queue, or another AI took it after two hours. Call take for the next one.";

#[derive(Clone, Copy, Deserialize, JsonSchema, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Suspect,
    Review,
    Decide,
}

const KINDS: [Kind; 3] = [Kind::Suspect, Kind::Review, Kind::Decide];

impl Kind {
    fn of(name: &str) -> Result<Self, Failure> {
        let kind = KINDS.into_iter().find(|kind| kind.name() == name);
        Ok(kind.ok_or_else(|| format!("no kind of task has the name {name}"))?)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Suspect => "suspect",
            Self::Review => "review",
            Self::Decide => "decide",
        }
    }
}

/// A place that can break the rule.
#[derive(Clone, Debug, Deserialize, JsonSchema, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    /// The path of the file, from the folder of the package.
    pub file: String,
    /// The whole line of the file.
    pub code: String,
    /// The sentence of the rule.
    pub rule: String,
    /// What another agent can check to see that the code breaks the rule.
    pub fact: String,
}

/// The answer of a suspect task.
#[derive(Clone, Debug, Deserialize, JsonSchema, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Found {
    /// The goal of the rule, what kind of thing the package is, and the answers to the questions of the rule.
    pub summary: String,
    /// How near the package is to the goal, and the weakest thing in it. It is no report.
    pub opinion: String,
    /// Each place that can break the rule. It can be empty.
    pub places: Vec<Place>,
}

/// What a review says of a report.
#[derive(Clone, Debug, Deserialize, JsonSchema, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The code breaks the rule: what shows it.
    Right(String),
    /// The code never broke the rule: why.
    Wrong(String),
    /// The report was right, and is not now: what changed, or the judgement of the repository.
    Closed(String),
}

/// A report, as a review and a reader of the checked reports see it.
#[derive(Debug, Serialize)]
pub struct Report {
    pub rule: String,
    pub package: String,
    pub file: String,
    pub code: String,
    /// The sentence of the rule.
    pub sentence: String,
    pub fact: String,
    pub state: String,
    /// What the last review says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// The answer of a task.
#[derive(Clone, Debug, Deserialize, JsonSchema, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// Of a suspect task.
    Found(Found),
    /// Of a review or a decide task: one for each report, in the order of the reports of the task.
    Outcomes(Vec<Outcome>),
}

/// The data of a job.
#[derive(Deserialize, Serialize)]
pub struct Task {
    /// The commit that the AI reads.
    pub commit: String,
    #[serde(flatten)]
    pub check: Check,
    /// The ids of the reports of a review, in the order of its answer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reports: Vec<i64>,
    /// Of a second review and of a decide task: what each review before it says, in the order of the reports.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub before: Vec<Vec<Outcome>>,
}

impl Task {
    fn of(job: &Job) -> Result<Self, Failure> {
        Ok(serde_json::from_value(job.data.clone())?)
    }

    fn job(&self, kind: Kind) -> Result<NewJob, Failure> {
        let Check { rule, package, rule_hash, package_hash } = &self.check;
        let name = kind.name();
        Ok(NewJob {
            name: name.to_owned(),
            // With the hashes, the same check never runs two times.
            key: match (kind, self.before.len()) {
                (Kind::Review, 1) => {
                    format!("{name} 2 {package} {rule} {package_hash} {rule_hash}")
                }
                _ => format!("{name} {package} {rule} {package_hash} {rule_hash}"),
            },
            group: group(&self.check),
            // Real work ends before a new search.
            priority: i32::from(kind != Kind::Suspect),
            data: serde_json::to_value(self)?,
        })
    }
}

/// This text of the rule.
fn group(check: &Check) -> String {
    format!("{} {}", check.rule, check.rule_hash)
}

/// A task that an AI has now.
pub struct Taken {
    pub kind: Kind,
    pub ticket: String,
    pub task: Task,
    pub reports: Vec<Report>,
}

/// Adds a suspect task for each check that the queue never had: the number of new ones. `checks` are all those of the commit.
///
/// The tasks that wait and are old go away: those of a rule or a package that is not there now, and those for which a new task
/// does the work again.
pub async fn push(
    database: &PgPool,
    repository: &str,
    Checks { commit, checks }: &Checks,
) -> Result<u64, Failure> {
    let mut change = database.begin().await?;
    let job = |check: &Check| {
        Task { commit: commit.clone(), check: check.clone(), reports: vec![], before: vec![] }
            .job(Kind::Suspect)
    };
    let jobs = checks.iter().map(job).collect::<Result<Vec<_>, _>>()?;
    let added = job_queue::add(&mut change, repository, &jobs).await?;
    let open = open(&mut change, repository, Kind::Suspect).await?;
    let is_old = |old: &Check| {
        let is_there = checks.iter().any(|check| is_same_pair(check, old));
        let is_done_again =
            open.iter().any(|(_, new)| is_same_pair(new, old) && checks.contains(new));
        !checks.contains(old) && (!is_there || is_done_again)
    };
    for kind in KINDS {
        remove_old(&mut change, repository, kind, is_old).await?;
    }
    change.commit().await?;
    Ok(added)
}

fn is_same_pair(a: &Check, b: &Check) -> bool {
    a.rule == b.rule && a.package == b.package
}

/// The number and the check of each task that has no end.
async fn open(
    db: &mut PgConnection,
    repository: &str,
    kind: Kind,
) -> Result<Vec<(i64, Check)>, Failure> {
    let jobs = job_queue::open(db, repository, kind.name()).await?;
    jobs.iter().map(|job| Ok((job.id, Task::of(job)?.check))).collect()
}

/// Removes the tasks that no AI has and that `is_old` names.
async fn remove_old(
    db: &mut PgConnection,
    repository: &str,
    kind: Kind,
    is_old: impl Fn(&Check) -> bool,
) -> Result<(), Failure> {
    let tasks = open(db, repository, kind).await?;
    let old: Vec<_> = tasks.iter().filter(|(_, check)| is_old(check)).map(|(id, _)| *id).collect();
    job_queue::remove(db, &old).await?;
    Ok(())
}

/// Gives the next task to `person`.
pub async fn take(
    database: &PgPool,
    repository: &str,
    kind: Option<Kind>,
    person: &str,
) -> Result<Option<Taken>, Failure> {
    let mut change = database.begin().await?;
    let name = kind.map(Kind::name);
    let Some(job) = job_queue::take(&mut change, repository, name, person, LOCK).await? else {
        return Ok(None);
    };
    let task = Task::of(&job)?;
    let reports = sqlx::query_as!(
        Report,
        "SELECT rule, package, file, code, sentence, fact, state, why FROM reports WHERE id = ANY($1)
           ORDER BY array_position($1, id)",
        &task.reports,
    )
    .fetch_all(&mut *change)
    .await?;
    change.commit().await?;
    let ticket = job.lock_token.ok_or("a job that was taken has no token")?;
    let kind = Kind::of(&job.name)?;
    Ok(Some(Taken { kind, ticket, task, reports }))
}

/// If a person stopped the tasks of the repository.
pub async fn is_paused(database: &PgPool, repository: &str) -> Result<bool, Failure> {
    Ok(job_queue::is_paused(&mut *database.acquire().await?, repository).await?)
}

/// Saves the answer of a task and says so, or says why it is refused. The answer of an old task changes no report: a newer task of
/// its rule and package is open.
pub async fn done(
    database: &PgPool,
    ticket: &str,
    answer: &Answer,
) -> Result<Result<&'static str, String>, Failure> {
    let mut change = database.begin().await?;
    let Some(job) = job_queue::locked(&mut change, ticket).await? else {
        return Ok(Err(NO_TICKET.to_owned()));
    };
    let task = Task::of(&job)?;
    if let Err(why) = check(task.reports.len(), answer) {
        return Ok(Err(why));
    }
    let mut all = Vec::new();
    for kind in KINDS {
        all.extend(open(&mut change, &job.queue, kind).await?);
    }
    if all.iter().any(|(id, check)| *id > job.id && is_same_pair(check, &task.check)) {
        job_queue::complete(&mut change, ticket, &serde_json::to_value(answer)?).await?;
        change.commit().await?;
        return Ok(Ok(OLD));
    }
    match answer {
        Answer::Found(Found { places, .. }) => {
            suspected(&mut change, &job.queue, task, places).await?;
        }
        Answer::Outcomes(outcomes) => {
            reviewed(&mut change, &job.queue, Kind::of(&job.name)?, task, outcomes).await?;
        }
    }
    job_queue::complete(&mut change, ticket, &serde_json::to_value(answer)?).await?;
    change.commit().await?;
    Ok(Ok(SAVED))
}

/// Saves the places of a check as reports, and adds their review. It takes the place of an older review of the rule and the package.
///
/// The review also gets the other open reports of the two: this is how a report closes after a change of the code or a judgement.
async fn suspected(
    db: &mut PgConnection,
    repository: &str,
    task: Task,
    places: &[Place],
) -> Result<(), Failure> {
    for kind in [Kind::Review, Kind::Decide] {
        remove_old(db, repository, kind, |old| is_same_pair(old, &task.check)).await?;
    }
    let Check { rule, package, .. } = &task.check;
    let mut found = Vec::new();
    for Place { file, code, rule: sentence, fact } in places {
        // The same line and the same sentence are the same report. White space does not count.
        let old = sqlx::query_scalar!(
            r"SELECT id FROM reports
                WHERE repository = $1 AND rule = $2 AND package = $3 AND file = $4
                  AND regexp_replace(code, '\s', '', 'g') = regexp_replace($5, '\s', '', 'g')
                  AND regexp_replace(sentence, '\s', '', 'g') = regexp_replace($6, '\s', '', 'g')",
            repository,
            rule,
            package,
            file,
            code,
            sentence,
        )
        .fetch_optional(&mut *db)
        .await?;
        if let Some(old) = old {
            found.push(old);
            continue;
        }
        sqlx::query!(
            "INSERT INTO reports (repository, rule, package, file, code, sentence, fact)
               VALUES ($1, $2, $3, $4, $5, $6, $7)",
            repository,
            rule,
            package,
            file,
            code,
            sentence,
            fact,
        )
        .execute(&mut *db)
        .await?;
    }
    // A wrong report never comes back. A closed one does when its line is found again: a correction or a judgement can go away.
    let reports = sqlx::query_scalar!(
        "SELECT id FROM reports
           WHERE repository = $1 AND rule = $2 AND package = $3
             AND (state IN ('initial', 'right') OR (state = 'closed' AND id = ANY($4)))
           ORDER BY id",
        repository,
        rule,
        package,
        &found,
    )
    .fetch_all(&mut *db)
    .await?;
    if !reports.is_empty() {
        let review = Task { reports, ..task }.job(Kind::Review)?;
        job_queue::add(db, repository, &[review]).await?;
    }
    Ok(())
}

/// Saves what a review says. The first one adds a second one. The second one saves the verdicts on which the two agree, and adds a
/// `decide` task for the other reports.
async fn reviewed(
    db: &mut PgConnection,
    repository: &str,
    kind: Kind,
    task: Task,
    outcomes: &[Outcome],
) -> Result<(), Failure> {
    if kind == Kind::Review && task.before.is_empty() {
        let second = Task { before: vec![outcomes.to_vec()], ..task }.job(Kind::Review)?;
        job_queue::add(db, repository, &[second]).await?;
        return Ok(());
    }
    let first = if kind == Kind::Review { task.before.first() } else { None };
    let (mut reports, mut one, mut two) = (vec![], vec![], vec![]);
    for (at, (report, outcome)) in task.reports.iter().zip(outcomes).enumerate() {
        match first.and_then(|first| first.get(at)) {
            Some(other) if discriminant(other) != discriminant(outcome) => {
                reports.push(*report);
                one.push(other.clone());
                two.push(outcome.clone());
            }
            _ => review(db, *report, outcome).await?,
        }
    }
    if !reports.is_empty() {
        let decide = Task { reports, before: vec![one, two], ..task }.job(Kind::Decide)?;
        job_queue::add(db, repository, &[decide]).await?;
    }
    Ok(())
}

async fn review(db: &mut PgConnection, report: i64, outcome: &Outcome) -> Result<(), Failure> {
    let (state, why) = match outcome {
        Outcome::Right(why) => ("right", why),
        Outcome::Wrong(why) => ("wrong", why),
        Outcome::Closed(why) => ("closed", why),
    };
    sqlx::query!(
        "UPDATE reports SET state = $2, why = $3, reviewed_at = now() WHERE id = $1",
        report,
        state,
        why,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// The checked reports of a repository that are open, and how many reports wait for a review.
pub async fn checked(
    database: &PgPool,
    repository: &str,
    package: Option<&str>,
) -> Result<(Vec<Report>, i64), Failure> {
    let reports = sqlx::query_as!(
        Report,
        "SELECT rule, package, file, code, sentence, fact, state, why FROM reports
           WHERE repository = $1 AND state = 'right' AND ($2::TEXT IS NULL OR package = $2)
           ORDER BY package, rule, file, id",
        repository,
        package,
    )
    .fetch_all(database)
    .await?;
    let waiting = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM reports
             WHERE repository = $1 AND state = 'initial' AND ($2::TEXT IS NULL OR package = $2)"#,
        repository,
        package,
    )
    .fetch_one(database)
    .await?;
    Ok((reports, waiting))
}

/// Gives a task back, for another AI.
pub async fn fail(
    database: &PgPool,
    ticket: &str,
    why: &str,
) -> Result<Result<(), String>, Failure> {
    let is_open = job_queue::fail(&mut *database.acquire().await?, ticket, why).await?;
    Ok(if is_open { Ok(()) } else { Err(NO_TICKET.to_owned()) })
}

/// Puts the task `number` of a cancelled agent back in the queue. `false`: no AI has it now.
pub async fn release(database: &PgPool, repository: &str, number: i64) -> Result<bool, Failure> {
    Ok(job_queue::release(&mut *database.acquire().await?, repository, number).await?)
}

/// Checks the form of an answer. `asked` is the number of reports of a review task, and 0 for a suspect task.
fn check(asked: usize, answer: &Answer) -> Result<(), String> {
    let filled = |texts: &[&String]| {
        let empty = texts.iter().any(|text| text.trim().is_empty());
        if empty { Err("A text of the answer is empty.".to_owned()) } else { Ok(()) }
    };
    match (asked, answer) {
        (0, Answer::Found(Found { summary, opinion, places })) => {
            // An AI that must explain the package and judge it cannot skip reading it.
            filled(&[summary, opinion])?;
            places
                .iter()
                .try_for_each(|place| filled(&[&place.file, &place.code, &place.rule, &place.fact]))
        }
        (0, Answer::Outcomes(_)) => Err("A suspect task needs `found`.".to_owned()),
        (asked, Answer::Outcomes(outcomes)) => {
            if asked != outcomes.len() {
                let sent = outcomes.len();
                return Err(format!("The task has {asked} reports, and you sent {sent} outcomes."));
            }
            outcomes.iter().try_for_each(|outcome| match outcome {
                Outcome::Right(why) | Outcome::Wrong(why) | Outcome::Closed(why) => filled(&[why]),
            })
        }
        (_, Answer::Found(_)) => Err("A review task needs `outcomes`.".to_owned()),
    }
}

//! The tasks of repolice, built on `job-queue`: a repository is a queue, and a task is a job.
//!
//! | Job | Its data | What its end does |
//! | --- | --- | --- |
//! | `suspect` | `Task` with no places | Its new places become a `review` job |
//! | `review` | `Task` with the ids of its places | Each place gets its outcome. A wrong one pauses this text of the rule |
//!
//! The server reads no code. Who pushes finds what changed, and the answer is checked only for its form.

use std::time::Duration;

use job_queue::{Job, NewJob};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};

use crate::answer::Failure;

/// An AI has a task for this time.
const LOCK: Duration = Duration::from_secs(2 * 3600);
const NO_TICKET: &str = "No open task has this ticket: it has an end, or another AI took it after two hours. Call take for the next one.";

/// A rule to check against a package, with the hashes that git has for them.
#[derive(Clone, Deserialize, JsonSchema, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// The name of the rule: repolice/rules/<rule>.md.
    pub rule: String,
    /// The folder of the package, from the root of the repository.
    pub package: String,
    /// The hash of the file of the rule: git rev-parse HEAD:repolice/rules/<rule>.md
    pub rule_hash: String,
    /// The hash of the folder of the package: git rev-parse HEAD:<package>
    pub package_hash: String,
}

#[derive(Clone, Copy, Deserialize, JsonSchema, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Suspect,
    Review,
}

impl Kind {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Suspect => "suspect",
            Self::Review => "review",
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

/// How a place of a review ended.
#[derive(Clone, Debug, Deserialize, JsonSchema, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The link of the pull request that corrects the code.
    PullRequest(String),
    /// The link of the issue that reports the place.
    Issue(String),
    /// Why the code does not break the rule.
    Wrong(String),
}

/// The answer of a task.
#[derive(Clone, Debug, Deserialize, JsonSchema, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// Of a suspect task: each place that can break the rule. It can be empty.
    Places(Vec<Place>),
    /// Of a review task: how each place ended, in the order of the places of the task.
    Outcomes(Vec<Outcome>),
}

/// The data of a job.
#[derive(Deserialize, Serialize)]
pub struct Task {
    /// The commit that the AI reads.
    pub commit: String,
    #[serde(flatten)]
    pub check: Check,
    /// The ids of the places of a review, in the order of its answer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<i64>,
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
            key: format!("{name} {package} {rule} {package_hash} {rule_hash}"),
            group: group(&self.check),
            // Real work ends before a new search.
            priority: i32::from(kind == Kind::Review),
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
    pub places: Vec<Place>,
}

/// A task, for the page.
pub struct Row {
    pub job: Job,
    pub task: Task,
    /// Of a complete task.
    pub answer: Option<Answer>,
}

/// Adds a suspect task for each check that the queue never had: the number of new ones. It takes the place of a task that waits
/// for the same rule and package with older hashes.
pub async fn push(
    database: &PgPool,
    repository: &str,
    commit: &str,
    checks: &[Check],
) -> Result<u64, Failure> {
    let mut change = database.begin().await?;
    let is_new = |check: &Check| !checks.contains(check);
    remove_old(&mut change, repository, Kind::Suspect, |old| {
        is_new(old) && checks.iter().any(|check| is_same_pair(check, old))
    })
    .await?;
    let job = |check: &Check| {
        Task { commit: commit.to_owned(), check: check.clone(), places: vec![] }.job(Kind::Suspect)
    };
    let jobs = checks.iter().map(job).collect::<Result<Vec<_>, _>>()?;
    let added = job_queue::add(&mut change, repository, &jobs).await?;
    change.commit().await?;
    Ok(added)
}

fn is_same_pair(a: &Check, b: &Check) -> bool {
    a.rule == b.rule && a.package == b.package
}

/// Removes the tasks that wait and that `is_old` names.
async fn remove_old(
    db: &mut PgConnection,
    repository: &str,
    kind: Kind,
    is_old: impl Fn(&Check) -> bool,
) -> Result<(), Failure> {
    let mut old = Vec::new();
    for job in job_queue::waiting(db, repository, kind.name()).await? {
        if is_old(&Task::of(&job)?.check) {
            old.push(job.id);
        }
    }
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
    let places = sqlx::query_as!(
        Place,
        "SELECT file, code, sentence AS rule, fact FROM places WHERE id = ANY($1)
           ORDER BY array_position($1, id)",
        &task.places,
    )
    .fetch_all(&mut *change)
    .await?;
    change.commit().await?;
    let ticket = job.lock_token.ok_or("a job that was taken has no token")?;
    let kind = if task.places.is_empty() { Kind::Suspect } else { Kind::Review };
    Ok(Some(Taken { kind, ticket, task, places }))
}

/// Saves the answer of a task, or says why it is refused.
pub async fn done(
    database: &PgPool,
    ticket: &str,
    answer: &Answer,
) -> Result<Result<(), String>, Failure> {
    let mut change = database.begin().await?;
    let Some(job) = job_queue::locked(&mut change, ticket).await? else {
        return Ok(Err(NO_TICKET.to_owned()));
    };
    let task = Task::of(&job)?;
    if let Err(why) = check(task.places.len(), answer) {
        return Ok(Err(why));
    }
    match answer {
        Answer::Places(places) => suspected(&mut change, &job.queue, task, places).await?,
        Answer::Outcomes(outcomes) => {
            for (place, outcome) in task.places.iter().zip(outcomes) {
                end(&mut change, *place, outcome).await?;
            }
            if outcomes.iter().any(|outcome| matches!(outcome, Outcome::Wrong(_))) {
                // The rule must change: its new text is another group.
                job_queue::pause(&mut change, &job.queue, &job.group).await?;
            }
        }
    }
    job_queue::complete(&mut change, ticket, &serde_json::to_value(answer)?).await?;
    change.commit().await?;
    Ok(Ok(()))
}

/// Saves the new places of a check, and adds their review. It takes the place of an older review of the rule and the package.
async fn suspected(
    db: &mut PgConnection,
    repository: &str,
    task: Task,
    places: &[Place],
) -> Result<(), Failure> {
    remove_old(db, repository, Kind::Review, |old| is_same_pair(old, &task.check)).await?;
    let Check { rule, package, package_hash, .. } = &task.check;
    let mut new = Vec::new();
    for Place { file, code, rule: sentence, fact } in places {
        // An issue reports the place with no end. A pull request ends it until the package changes. White space does not count.
        let id = sqlx::query_scalar!(
            r"INSERT INTO places (repository, rule, package, package_hash, file, code, sentence, fact)
                SELECT $1, $2, $3, $4, $5, $6, $7, $8 WHERE NOT EXISTS (
                  SELECT FROM places JOIN outcomes ON place = id
                    WHERE repository = $1 AND rule = $2 AND package = $3 AND file = $5
                      AND regexp_replace(code, '\s', '', 'g') = regexp_replace($6, '\s', '', 'g')
                      AND regexp_replace(sentence, '\s', '', 'g') = regexp_replace($7, '\s', '', 'g')
                      AND (kind = 'issue' OR (kind = 'pull_request' AND package_hash = $4)))
                RETURNING id",
            repository,
            rule,
            package,
            package_hash,
            file,
            code,
            sentence,
            fact,
        )
        .fetch_optional(&mut *db)
        .await?;
        new.extend(id);
    }
    if !new.is_empty() {
        let review = Task { places: new, ..task }.job(Kind::Review)?;
        job_queue::add(db, repository, &[review]).await?;
    }
    Ok(())
}

async fn end(db: &mut PgConnection, place: i64, outcome: &Outcome) -> Result<(), Failure> {
    let (kind, value) = match outcome {
        Outcome::PullRequest(link) => ("pull_request", link),
        Outcome::Issue(link) => ("issue", link),
        Outcome::Wrong(why) => ("wrong", why),
    };
    sqlx::query!(
        "INSERT INTO outcomes (place, kind, value) VALUES ($1, $2, $3)",
        place,
        kind,
        value,
    )
    .execute(db)
    .await?;
    Ok(())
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

/// Checks the form of an answer. `asked` is the number of places of a review task, and 0 for a suspect task.
fn check(asked: usize, answer: &Answer) -> Result<(), String> {
    let filled = |texts: &[&String]| {
        let empty = texts.iter().any(|text| text.trim().is_empty());
        if empty { Err("A text of the answer is empty.".to_owned()) } else { Ok(()) }
    };
    match (asked, answer) {
        (0, Answer::Places(places)) => places
            .iter()
            .try_for_each(|place| filled(&[&place.file, &place.code, &place.rule, &place.fact])),
        (0, Answer::Outcomes(_)) => Err("A suspect task needs `places`.".to_owned()),
        (asked, Answer::Outcomes(outcomes)) => {
            if asked != outcomes.len() {
                let sent = outcomes.len();
                return Err(format!("The task has {asked} places, and you sent {sent} outcomes."));
            }
            outcomes.iter().try_for_each(|outcome| match outcome {
                Outcome::PullRequest(link) | Outcome::Issue(link)
                    if !link.starts_with("https://") =>
                {
                    Err(format!("`{link}` is not a link."))
                }
                Outcome::PullRequest(text) | Outcome::Issue(text) | Outcome::Wrong(text) => {
                    filled(&[text])
                }
            })
        }
        (_, Answer::Places(_)) => Err("A review task needs `outcomes`.".to_owned()),
    }
}

/// The newest tasks, for the page: those with no end first.
pub async fn newest(database: &PgPool) -> Result<Vec<Row>, Failure> {
    let jobs = job_queue::newest(&mut *database.acquire().await?, 200).await?;
    let row = |job: Job| {
        let answer = job.result.clone().map(serde_json::from_value).transpose()?;
        Ok(Row { task: Task::of(&job)?, answer, job })
    };
    jobs.into_iter().map(row).collect()
}

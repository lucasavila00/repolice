//! The tasks of repolice, built on `job-queue`: a repository is a queue, and a task is a job.
//!
//! | Job | Its data | What its end does |
//! | --- | --- | --- |
//! | `suspect` | `Task` with no reports | Its places become initial reports. The open reports become a `review` job |
//! | `review`, for a cheap model | `Task` with the ids of its reports | The first one adds a second one, which does not show the first answer. When the two agree on a report, it is right, wrong or closed. The others become a `decide` job |
//! | `decide`, for a strong model | `Task` with the reports on which the two reviews do not agree | Each report is right, wrong or closed |
//!
//! A suspect task is about what changed in the package after its last check with the same text of the rule. With no such check, it is
//! about the full package. A model can read only the lines that changed, so a package that is quiet has a full check too.
//!
//! The server reads no code. Who pushes finds what changed, and the answer is checked only for its form.

use std::mem::discriminant;
use std::time::Duration;

use chrono::Utc;
use job_queue::view::{Filter, State, counts};
use job_queue::{Job, NewJob};
use repolice_core::{Check, Checks};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};

use crate::answer::Failure;

/// An AI has a task for this time.
const LOCK: Duration = Duration::from_secs(2 * 3600);
/// A package is quiet when it did not change for this time.
const QUIET_HOURS: i64 = 3;
const SAVED: &str = "Saved.";
const OLD: &str = "Your task has its end, but the rule or the package changed while you did it. Your answer is saved, and a newer task does the check again on the new code.";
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
    /// This check is about the full package, also when it had a check before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub full: bool,
    /// The commit of the last check, when this one is only about what changed after it. `take` writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}

impl Task {
    fn of(job: &Job) -> Result<Self, Failure> {
        Ok(serde_json::from_value(job.data.clone())?)
    }

    fn job(&self, kind: Kind) -> Result<NewJob, Failure> {
        let Check { rule, package, rule_hash, package_hash } = &self.check;
        let name = kind.name();
        let second = if kind == Kind::Review && self.before.len() == 1 { " 2" } else { "" };
        let full = if self.full { " full" } else { "" };
        // With the hashes, the same check never runs two times.
        let mut key = format!("{name}{full}{second} {package} {rule} {package_hash} {rule_hash}");
        // The places of an old answer have a review of their own, with the same hashes as the review of the newer task.
        if let Some(first) = self.reports.first() {
            key = format!("{key} {first}");
        }
        Ok(NewJob {
            name: name.to_owned(),
            key,
            group: group(&self.check),
            // Real work ends before a new search, and a change is searched before a package that is quiet.
            priority: match kind {
                Kind::Suspect if self.full => -1,
                Kind::Suspect => 0,
                Kind::Review | Kind::Decide => 1,
            },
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
    /// The reports of a review. For a check of what changed: the open reports of the rule and the package.
    pub reports: Vec<Report>,
}

/// Adds a suspect task for each check that the queue never had: the number of new ones. `checks` are all those of the commit.
///
/// When an older check of the rule and the package waits, the new one takes its place in the queue. So a package that changes at
/// each commit has one task that waits, and its turn comes.
///
/// The tasks that wait and are old go away: those of a rule or a package that is not there now, and those for which a new task
/// does the work again. The open reports of a rule or a package that is not there now close: no task can look at them again.
///
/// A package that is quiet gets a full check, when the last one was only about a change.
pub async fn push(
    database: &PgPool,
    repository: &str,
    Checks { commit, checks }: &Checks,
) -> Result<u64, Failure> {
    let mut change = database.begin().await?;
    let job = |check: &Check, full: bool| {
        let (commit, check) = (commit.clone(), check.clone());
        Task { commit, check, reports: vec![], before: vec![], full, base: None }.job(Kind::Suspect)
    };
    let jobs = checks.iter().map(|check| job(check, false)).collect::<Result<Vec<_>, _>>()?;
    let mut added = 0;
    for (id, old) in open(&mut change, repository, Kind::Suspect).await? {
        let new = checks.iter().zip(&jobs).find(|(check, _)| is_same_pair(check, &old));
        // A task with a higher number is newer, and `done` needs this. So only the newest one of the two gives its number.
        if let Some((check, job)) = new
            && *check != old
            && newer(&mut change, repository, id, check).await?.is_empty()
            && job_queue::replace(&mut change, repository, id, job).await?
        {
            added += 1;
        }
    }
    added += job_queue::add(&mut change, repository, &jobs).await?;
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
    if !checks.is_empty() {
        close_gone(&mut change, repository, commit, checks).await?;
    }
    let quiet = quiet(&mut change, repository, checks).await?;
    let full = quiet.iter().map(|check| job(check, true)).collect::<Result<Vec<_>, _>>()?;
    added += job_queue::add(&mut change, repository, &full).await?;
    change.commit().await?;
    Ok(added)
}

/// The checks that have no open task, and whose last check was about a change and is some hours old.
async fn quiet<'a>(
    db: &mut PgConnection,
    repository: &str,
    checks: &'a [Check],
) -> Result<Vec<&'a Check>, Failure> {
    let mut busy = Vec::new();
    for kind in KINDS {
        busy.extend(open(db, repository, kind).await?);
    }
    let mut quiet = Vec::new();
    for check in checks {
        if busy.iter().any(|(_, open)| is_same_pair(open, check)) {
            continue;
        }
        if let Some(last) = checked_before(db, repository, check).await?.last()
            && Task::of(last)?.base.is_some()
            && (Utc::now() - last.added_at).num_hours() >= QUIET_HOURS
        {
            quiet.push(check);
        }
    }
    Ok(quiet)
}

/// The suspect tasks of this package and this text of the rule that have an answer. The newest one is the last.
async fn checked_before(
    db: &mut PgConnection,
    repository: &str,
    Check { rule, package, rule_hash, .. }: &Check,
) -> Result<Vec<Job>, Failure> {
    let same = json!({ "rule": rule, "package": package, "rule_hash": rule_hash });
    Ok(job_queue::completed(db, repository, Kind::Suspect.name(), &same).await?)
}

/// Closes the open reports of each rule and package that is not in `checks`, which are all those of the commit.
async fn close_gone(
    db: &mut PgConnection,
    repository: &str,
    commit: &str,
    checks: &[Check],
) -> Result<(), Failure> {
    let texts = |of: fn(&Check) -> &String| checks.iter().map(of).cloned().collect::<Vec<_>>();
    sqlx::query!(
        "UPDATE reports SET state = 'closed', why = $2, reviewed_at = now()
           WHERE repository = $1 AND state IN ('initial', 'right')
             AND (rule, package) NOT IN (SELECT * FROM UNNEST($3::TEXT[], $4::TEXT[]))",
        repository,
        format!("The package or the rule is not in the repository at the commit {commit}."),
        &texts(|check| &check.rule),
        &texts(|check| &check.package),
    )
    .execute(db)
    .await?;
    Ok(())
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
    let mut task = Task::of(&job)?;
    let ticket = job.lock_token.ok_or("a job that was taken has no token")?;
    let kind = Kind::of(&job.name)?;
    if kind == Kind::Suspect && !task.full {
        // Not at the push: a task can have its end after it. An answer can come late, so the number says which check is the newest.
        let before = checked_before(&mut change, repository, &task.check).await?;
        let last = before.iter().rfind(|before| before.id < job.id);
        task.base = last.map(Task::of).transpose()?.map(|last| last.commit);
        job_queue::set_data(&mut change, &ticket, &serde_json::to_value(&task)?).await?;
    }
    let reports = if kind == Kind::Suspect && task.base.is_some() {
        sqlx::query_as!(
            Report,
            "SELECT rule, package, file, code, sentence, fact, state, why FROM reports
               WHERE repository = $1 AND rule = $2 AND package = $3 AND state IN ('initial', 'right')
               ORDER BY id",
            repository,
            task.check.rule,
            task.check.package,
        )
        .fetch_all(&mut *change)
        .await?
    } else {
        sqlx::query_as!(
            Report,
            "SELECT rule, package, file, code, sentence, fact, state, why FROM reports WHERE id = ANY($1)
               ORDER BY array_position($1, id)",
            &task.reports,
        )
        .fetch_all(&mut *change)
        .await?
    };
    change.commit().await?;
    Ok(Some(Taken { kind, ticket, task, reports }))
}

/// If a person stopped the tasks of the repository.
pub async fn is_paused(database: &PgPool, repository: &str) -> Result<bool, Failure> {
    Ok(job_queue::is_paused(&mut *database.acquire().await?, repository).await?)
}

/// A task that has its end now.
pub struct Ended {
    /// What happened to the answer.
    pub said: &'static str,
    /// The task in one line, for the AI that started this one.
    pub line: String,
}

/// How many tasks of each kind wait, and how many an AI has: the only thing that says if the queue is empty.
pub async fn left(db: &mut PgConnection, repository: &str) -> Result<String, Failure> {
    let mut left = Vec::new();
    for kind in KINDS {
        let name = kind.name();
        let filter =
            Filter { queue: Some(repository.to_owned()), name: Some(name.to_owned()), find: None };
        let counts = counts(db, &filter).await?;
        let of = |state| counts.iter().find(|(it, _)| *it == state).map_or(0, |(_, count)| *count);
        left.push(format!("{name} {} wait, {} run", of(State::Waiting), of(State::Active)));
    }
    Ok(left.join("; "))
}

/// Saves the answer of a task and says so, or says why it is refused.
///
/// The task is old when `push` added a newer suspect task of its rule and package. What its answer says is still useful, so its reports
/// and verdicts stay, but the next work is on the new code:
///
/// | The newer suspect task | The places of an old answer | The verdicts of an old answer |
/// | --- | --- | --- |
/// | is open | They become reports. The review of the newer task takes them | They count. That review looks at the right ones again |
/// | has its end | They become reports, with a review of their own | They stay only in the job: that review has the same reports, and read newer code |
pub async fn done(
    database: &PgPool,
    ticket: &str,
    answer: &Answer,
) -> Result<Result<Ended, String>, Failure> {
    let mut change = database.begin().await?;
    let Some(job) = job_queue::locked(&mut change, ticket).await? else {
        return Ok(Err(NO_TICKET.to_owned()));
    };
    let task = Task::of(&job)?;
    if let Err(why) = check(task.reports.len(), answer) {
        return Ok(Err(why));
    }
    let places = match answer {
        Answer::Found(found) => format!(", {} places", found.places.len()),
        Answer::Outcomes(outcomes) => format!(", {} reports", outcomes.len()),
    };
    let Check { rule, package, .. } = &task.check;
    let this = format!("DONE task {}: {} {rule} {package}{places}.", job.id, job.name);
    let newer = newer(&mut change, &job.queue, job.id, &task.check).await?;
    match (answer, newer.last()) {
        (Answer::Found(Found { places, .. }), None) => {
            suspected(&mut change, &job.queue, task, places).await?;
        }
        (Answer::Found(Found { places, .. }), Some(newest)) => {
            let (_, reports) = save(&mut change, &job.queue, &task.check, places).await?;
            if newest.result.is_some() {
                let task = Task { reports, ..Task::of(newest)? };
                add_review(&mut change, &job.queue, task).await?;
            }
        }
        (Answer::Outcomes(outcomes), newest) => {
            if newer.iter().all(|job| job.result.is_none()) {
                let (kind, is_old) = (Kind::of(&job.name)?, newest.is_some());
                reviewed(&mut change, &job.queue, kind, task, outcomes, is_old).await?;
            }
        }
    }
    job_queue::complete(&mut change, ticket, &serde_json::to_value(answer)?).await?;
    let line = format!("{this} Queue: {}.", left(&mut change, &job.queue).await?);
    change.commit().await?;
    Ok(Ok(Ended { said: if newer.is_empty() { SAVED } else { OLD }, line }))
}

/// The suspect tasks of this rule and package that came after the task `id`, and that did not fail. The newest one is the last.
async fn newer(
    db: &mut PgConnection,
    repository: &str,
    id: i64,
    Check { rule, package, .. }: &Check,
) -> Result<Vec<Job>, Failure> {
    let pair = json!({ "rule": rule, "package": package });
    Ok(job_queue::after(db, repository, id, Kind::Suspect.name(), &pair).await?)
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
    let (found, _) = save(db, repository, &task.check, places).await?;
    // A closed report comes back when its line is found again: a correction or a judgement can go away. A wrong one comes back only
    // when the text of the rule is also another one than at its verdict.
    let reports = sqlx::query_scalar!(
        "SELECT id FROM reports
           WHERE repository = $1 AND rule = $2 AND package = $3
             AND (state IN ('initial', 'right')
               OR (id = ANY($4) AND (state = 'closed' OR rule_hash IS DISTINCT FROM $5)))
           ORDER BY id",
        repository,
        task.check.rule,
        task.check.package,
        &found,
        task.check.rule_hash,
    )
    .fetch_all(&mut *db)
    .await?;
    add_review(db, repository, Task { reports, ..task }).await
}

async fn add_review(db: &mut PgConnection, repository: &str, task: Task) -> Result<(), Failure> {
    if !task.reports.is_empty() {
        job_queue::add(db, repository, &[task.job(Kind::Review)?]).await?;
    }
    Ok(())
}

/// Saves the places that are no report yet: the ids of the reports that were there, and those of the new ones.
async fn save(
    db: &mut PgConnection,
    repository: &str,
    Check { rule, package, .. }: &Check,
    places: &[Place],
) -> Result<(Vec<i64>, Vec<i64>), Failure> {
    let (mut found, mut new) = (vec![], vec![]);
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
        let id = sqlx::query_scalar!(
            "INSERT INTO reports (repository, rule, package, file, code, sentence, fact)
               VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
            repository,
            rule,
            package,
            file,
            code,
            sentence,
            fact,
        )
        .fetch_one(&mut *db)
        .await?;
        new.push(id);
    }
    Ok((found, new))
}

/// Saves what a review says. The first one adds a second one. The second one saves the verdicts on which the two agree, and adds a
/// `decide` task for the other reports. The answer of an old task adds no task: the review of the newer one does this work.
async fn reviewed(
    db: &mut PgConnection,
    repository: &str,
    kind: Kind,
    task: Task,
    outcomes: &[Outcome],
    is_old: bool,
) -> Result<(), Failure> {
    if kind == Kind::Review && task.before.is_empty() {
        if !is_old {
            let second = Task { before: vec![outcomes.to_vec()], ..task }.job(Kind::Review)?;
            job_queue::add(db, repository, &[second]).await?;
        }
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
            _ => review(db, *report, &task.check.rule_hash, outcome).await?,
        }
    }
    if !is_old && !reports.is_empty() {
        let decide = Task { reports, before: vec![one, two], ..task }.job(Kind::Decide)?;
        job_queue::add(db, repository, &[decide]).await?;
    }
    Ok(())
}

/// Saves the verdict on a report. `rule_hash` is the text of the rule that the review read.
async fn review(
    db: &mut PgConnection,
    report: i64,
    rule_hash: &str,
    outcome: &Outcome,
) -> Result<(), Failure> {
    let (state, why) = match outcome {
        Outcome::Right(why) => ("right", why),
        Outcome::Wrong(why) => ("wrong", why),
        Outcome::Closed(why) => ("closed", why),
    };
    sqlx::query!(
        "UPDATE reports SET state = $2, why = $3, rule_hash = $4, reviewed_at = now() WHERE id = $1",
        report,
        state,
        why,
        rule_hash,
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

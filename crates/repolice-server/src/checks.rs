//! The checks and the tasks of repolice.
//!
//! **A check** is a row of the table `checks`: a rule and a package, as the last `push` saw them. It is not a task that waits. It is
//! a thing that we want to be true: a model that is good at it did a `suspect` look at this code. A change of the code makes it
//! false again.
//!
//! **A task** is a job of `job-queue`. A repository is a queue.
//!
//! | Job | What makes it | What its end does |
//! | --- | --- | --- |
//! | `suspect`: the look that a check needs | `take`, when the check waits for it | Its places become initial reports. These and the checked reports that need a review again become a `review` job, without those that are in an open `review` or `decide` job |
//! | `hint`: one more look | `take`, for each model that asks and did not look | Its places become initial reports, which wait for the review after the `suspect` look. After that look, the new places have a review of their own |
//! | `review` | The end of a look | The first one adds a second one, for another model, which does not show the first answer. When the two agree on a report, it is right, wrong or closed, and a right one has the higher one of the two levels. The others become a `decide` job |
//! | `decide` | The end of a second review | Each report is right, wrong or closed |
//!
//! `models.rs` says which model can do which one.
//!
//! **A batch** is only a way to take tasks. `repolice.json` names checks that belong together, and the table has the batch of each one.
//! `take` gives the next task, and with it the tasks of the same kind that wait for the same check, and in its batch. Each one is a
//! job of its own, with its own answer. The queue knows nothing of a batch.
//!
//! A look is about what changed in the package after the last look of the same model at other code, with the same text of the rule.
//! With no such look, it is about the full package. A model can read only the lines that changed, so a package that is quiet has full looks too.
//!
//! **A checked report needs a review again** when a `suspect` look says that it can be different now: a look at the full package did not
//! find it, or a look at a change names it in `touched`. A look never closes it: only the review does.
//!
//! A look stops no review, and a push only those of a rule or a package that is gone. `take` gives a `review` or a `decide` task with the commit and the hashes that its check has then,
//! and the answers before it stay. A task that an AI has during a push keeps its commit, and its answer counts.
//!
//! The server reads no code. Who pushes finds what changed, and the answer is checked only for its form.

use std::fmt::Display;
use std::mem::discriminant;
use std::time::Duration;

use chrono::{DateTime, Utc};
use job_queue::view::{Filter, State, jobs};
use job_queue::{Job, NewJob, Which};
use repolice_core::{Check, Checks, Push};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use ts_rs::TS;

use crate::answer::Failure;
use crate::reports::{LEVELS, Level, Review, Verdict, Waits};

/// An AI has a task for this time.
const LOCK: Duration = Duration::from_secs(2 * 3600);
/// A model that failed a check this number of times does not get it again before its code changes. If not, one check that it cannot
/// do holds it forever.
const MOST_FAILURES: usize = 3;
const SAVED: &str = "Saved.";
const OLD_LOOK: &str = "Saved. But the rule or the package changed while you did the task, or its full check is due now. So your places are saved, and the new code still needs a look.";
const OLD_REVIEW: &str = "Saved. But a newer review has the same reports and reads newer code, so only its verdicts count.";
const NO_TOUCHED: &str = "Your task is about a change, so `found` needs `touched`: the numbers of the reports of `Open reports` that the change touches. With none, it is [].";
const NO_TICKET: &str = "No open task has this ticket: it has an end, or you gave it back, or its two hours ended, or its package or its rule is not in repolice now. Call take for the next one.";

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Hint,
    Suspect,
    Review,
    Decide,
}

pub const KINDS: [Kind; 4] = [Kind::Hint, Kind::Suspect, Kind::Review, Kind::Decide];

/// The jobs that are a look at a check.
const LOOKS: [&str; 2] = [Kind::Hint.name(), Kind::Suspect.name()];
const EVERY: [&str; 4] =
    [Kind::Hint.name(), Kind::Suspect.name(), Kind::Review.name(), Kind::Decide.name()];

impl Kind {
    fn of(name: &str) -> Result<Self, Failure> {
        let kind = KINDS.into_iter().find(|kind| kind.name() == name);
        Ok(kind.ok_or_else(|| format!("no kind of task has the name {name}"))?)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Hint => "hint",
            Self::Suspect => "suspect",
            Self::Review => "review",
            Self::Decide => "decide",
        }
    }

    /// If it is a look at a check, and not at reports.
    pub const fn is_look(self) -> bool {
        matches!(self, Self::Hint | Self::Suspect)
    }
}

/// A place that can break the rule.
#[derive(Clone, Debug, Deserialize, JsonSchema, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    /// The path of the file, from the folder of the package. Of a task with more than one package: from the root of the repository.
    pub file: String,
    /// The whole line of the file.
    pub code: String,
    /// The sentence of the rule.
    pub rule: String,
    /// What another agent can check to see that the code breaks the rule.
    pub fact: String,
}

/// The answer of a suspect or a hint task.
#[derive(Clone, Debug, Deserialize, JsonSchema, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Found {
    /// The goal of the rule, what kind of thing the package is, and the answers to the questions of the rule.
    pub summary: String,
    /// How near the package is to the goal, and the weakest thing in it. It is no report.
    pub opinion: String,
    /// Each place that can break the rule. It can be empty.
    pub places: Vec<Place>,
    /// Only of a task with `Open reports`, and necessary there: the numbers of those that the change touches. It can be empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub touched: Option<Vec<i64>>,
}

/// What a review says of a report.
#[derive(Clone, Debug, Deserialize, JsonSchema, PartialEq, Serialize)]
#[serde(try_from = "OutcomeForm", into = "OutcomeForm")]
pub enum Outcome {
    /// The code breaks the rule: what shows it. An answer from before the levels has none.
    Right(String, Option<Level>),
    /// The code never broke the rule: why.
    Wrong(String),
    /// The report was right, and is not now: what changed, or the judgement of the repository.
    Closed(String),
}

/// One of `right`, `wrong` and `closed`. Only `right` has a `level` next to it, and needs it.
#[derive(Default, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
struct OutcomeForm {
    /// The code breaks the rule: what shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    right: Option<String>,
    /// The code never broke the rule: why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wrong: Option<String>,
    /// The report was right, and is not now: what changed, or the judgement of the repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    closed: Option<String>,
    /// Who gets a wrong result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    level: Option<Level>,
}

impl TryFrom<OutcomeForm> for Outcome {
    type Error = &'static str;

    fn try_from(form: OutcomeForm) -> Result<Self, Self::Error> {
        match form {
            OutcomeForm { right: Some(why), wrong: None, closed: None, level } => {
                Ok(Self::Right(why, level))
            }
            OutcomeForm { right: None, wrong: Some(why), closed: None, level: None } => {
                Ok(Self::Wrong(why))
            }
            OutcomeForm { right: None, wrong: None, closed: Some(why), level: None } => {
                Ok(Self::Closed(why))
            }
            _ => Err(
                "an outcome has one of `right`, `wrong` and `closed`, and only `right` has a `level`",
            ),
        }
    }
}

impl From<Outcome> for OutcomeForm {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Right(why, level) => Self { right: Some(why), level, ..Self::default() },
            Outcome::Wrong(why) => Self { wrong: Some(why), ..Self::default() },
            Outcome::Closed(why) => Self { closed: Some(why), ..Self::default() },
        }
    }
}

impl Outcome {
    /// Its verdict, its reason and its level.
    fn parts(&self) -> (Verdict, &str, Option<Level>) {
        match self {
            Self::Right(why, level) => (Verdict::Right, why, *level),
            Self::Wrong(why) => (Verdict::Wrong, why, None),
            Self::Closed(why) => (Verdict::Closed, why, None),
        }
    }
}

/// Of two reviews that agree, the one that counts: the second one, or the first one when its level is higher.
fn higher<'a>(first: &'a Outcome, second: &'a Outcome) -> &'a Outcome {
    match (first, second) {
        (Outcome::Right(_, Some(one)), Outcome::Right(_, two))
            if two.is_none_or(|two| *one < two) =>
        {
            first
        }
        _ => second,
    }
}

/// A report, as a review and a reader of the checked reports see it.
#[derive(Debug, Serialize)]
pub struct Report {
    /// Its number. Only the AI of a look at a change needs it.
    #[serde(skip)]
    pub id: i64,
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
    /// A review does not see it: it chooses the level itself.
    #[serde(skip)]
    pub level: Option<Level>,
}

/// The answer of a task.
#[derive(Clone, Debug, Deserialize, JsonSchema, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// Of a suspect or a hint task.
    Found(Found),
    /// Of a review or a decide task: one for each report, in the order of the reports of the task.
    Outcomes(Vec<Outcome>),
}

/// The data of a job.
#[derive(Deserialize, Serialize)]
pub struct Task {
    /// The commit that the AI reads. `take` writes the newest one, with its hashes, in a `review` or a `decide` task.
    pub commit: String,
    #[serde(flatten)]
    pub check: Check,
    /// The ids of the reports of a review, in the order of its answer. Of a look at a change: those of the open reports that it shows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reports: Vec<i64>,
    /// Of a second review and of a decide task: what each review before it says, in the order of the reports.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub before: Vec<Vec<Outcome>>,
    /// Of a second review: the model of the first one. `take` never gives the task to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_by: Option<String>,
    /// The model that does the task, as `model_name` writes it. `take` writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Of a look: the commit of the last look of this model, when this one is only about what changed after it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// The folder of the tasks that the AI took together, when it took more than one. `take` writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<String>,
}

impl Task {
    /// A first review of these reports.
    fn review(commit: String, check: Check, reports: Vec<i64>) -> Self {
        Self {
            commit,
            check,
            reports,
            before: vec![],
            reviewed_by: None,
            model: None,
            base: None,
            batch: None,
        }
    }

    fn of(job: &Job) -> Result<Self, Failure> {
        Ok(serde_json::from_value(job.data.clone())?)
    }

    /// `of` makes the key a new one: the queue never adds the same key again.
    fn job(&self, kind: Kind, of: impl Display) -> Result<NewJob, Failure> {
        let Check { rule, package, rule_hash, .. } = &self.check;
        let name = kind.name();
        let second = if kind == Kind::Review && self.before.len() == 1 { " 2" } else { "" };
        Ok(NewJob {
            name: name.to_owned(),
            key: format!("{name}{second} {package} {rule} {of}"),
            // This text of the rule.
            group: format!("{rule} {rule_hash}"),
            priority: 0,
            // A look that fails is not tried again: its check still needs one, and the next model that asks gets it.
            most_attempts: if kind.is_look() { 1 } else { 3 },
            data: serde_json::to_value(self)?,
        })
    }
}

/// A row of the table `checks`.
struct Row {
    commit: String,
    check: Check,
    changed_at: DateTime<Utc>,
    suspected_by: Option<String>,
    hinted_by: Vec<String>,
    is_full: bool,
    /// No `suspect` look was there since it came. A package that was away can have old looks, and its reports closed.
    is_new: bool,
}

impl Row {
    /// If it waits for a `suspect` look: no model finished one at these hashes, and none does one now.
    fn waits(&self, running: &[Open]) -> bool {
        let has = |open: &Open| open.kind == Kind::Suspect && open.task.check == self.check;
        self.suspected_by.is_none() && !running.iter().any(has)
    }

    /// If this model can give a hint: it did not look at these hashes in any way, and does not do it now.
    fn can_hint(&self, model: &str, running: &[Open]) -> bool {
        let model = Some(model);
        let has =
            |open: &Open| open.task.model.as_deref() == model && open.task.check == self.check;
        self.suspected_by.as_deref() != model
            && !self.hinted_by.iter().any(|one| Some(&**one) == model)
            && !running.iter().any(has)
    }

    /// If this model can have a look of this kind at it now. `failed` has the looks that the model failed.
    fn is_for(&self, kind: Kind, model: &str, running: &[Open], failed: &[Task]) -> bool {
        let is_free =
            if kind == Kind::Hint { self.can_hint(model, running) } else { self.waits(running) };
        is_free && self.failures(failed) < MOST_FAILURES
    }

    /// How many of these tasks are about it, at these hashes.
    fn failures(&self, failed: &[Task]) -> usize {
        failed.iter().filter(|task| task.check == self.check).count()
    }
}

/// Holds the checks of a repository until the end of the transaction. So each change of them sees the one before it, and two models
/// that ask at the same moment do not get the same look. Read the checks and the jobs only after it.
async fn hold(db: &mut PgConnection, repository: &str) -> Result<(), Failure> {
    sqlx::query!(
        "SELECT FROM checks WHERE repository = $1 ORDER BY rule, package FOR UPDATE",
        repository,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// The check of this rule and this package, as it is now.
async fn now(db: &mut PgConnection, repository: &str, old: &Check) -> Result<Option<Row>, Failure> {
    Ok(rows(db, repository).await?.into_iter().find(|row| is_same_pair(&row.check, old)))
}

/// The checks of a repository.
async fn rows(db: &mut PgConnection, repository: &str) -> Result<Vec<Row>, Failure> {
    let rows = sqlx::query!(
        "SELECT commit, rule, package, rule_hash, package_hash, changed_at, suspected_by, hinted_by, is_full, is_new
           FROM checks WHERE repository = $1 ORDER BY rule, package",
        repository,
    )
    .fetch_all(db)
    .await?;
    let rows = rows.into_iter().map(|row| Row {
        commit: row.commit,
        check: Check {
            rule: row.rule,
            package: row.package,
            rule_hash: row.rule_hash,
            package_hash: row.package_hash,
        },
        changed_at: row.changed_at,
        suspected_by: row.suspected_by,
        hinted_by: row.hinted_by,
        is_full: row.is_full,
        is_new: row.is_new,
    });
    Ok(rows.collect())
}

/// Each repository that has checks.
pub async fn repositories(database: &PgPool) -> Result<Vec<String>, Failure> {
    let names = sqlx::query_scalar!("SELECT DISTINCT repository FROM checks ORDER BY repository");
    Ok(names.fetch_all(database).await?)
}

/// How many checks of a repository wait for a `suspect` look. A look that an AI does now is a job, and is not in this number.
pub async fn waiting_looks(database: &PgPool, repository: &str) -> Result<usize, Failure> {
    let all = all(database, repository).await?;
    Ok(all.iter().filter(|check| check.look == Step::Waits).count())
}

/// Where a check is in one stage of the work. `waits`: an AI must do it. `runs`: an AI does it now. `done`: nothing is left in this stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Waits,
    Runs,
    Done,
}

/// A rule and a package, and where it is in each stage. It can be in more than one: a package changes while its reports wait for a review.
#[derive(Serialize, TS)]
pub struct CheckOf {
    pub rule: String,
    pub package: String,
    pub look: Step,
    pub first: Step,
    pub second: Step,
    pub decision: Step,
}

/// The checks of a repository, in the order of the rules and then of the packages.
pub async fn all(database: &PgPool, repository: &str) -> Result<Vec<CheckOf>, Failure> {
    let db = &mut *database.acquire().await?;
    let tasks = open(db, repository, &EVERY).await?;
    let looks: Vec<_> = open(db, repository, &[Kind::Suspect.name()]).await?;
    let of = |row: Row| {
        let here: Vec<_> =
            tasks.iter().filter(|open| is_same_pair(&open.task.check, &row.check)).collect();
        let step = |waits: Waits| {
            let mut of_step = here.iter().filter(|open| open.waits() == Some(waits)).peekable();
            match (of_step.peek().is_some(), of_step.any(|open| open.is_taken)) {
                (false, _) => Step::Done,
                (true, true) => Step::Runs,
                (true, false) => Step::Waits,
            }
        };
        let look = match (row.waits(&looks), row.suspected_by.is_none()) {
            (true, _) => Step::Waits,
            (false, true) => Step::Runs,
            (false, false) => Step::Done,
        };
        let [first, second, decision] = [Waits::First, Waits::Second, Waits::Decision].map(step);
        CheckOf { rule: row.check.rule, package: row.check.package, look, first, second, decision }
    };
    Ok(rows(db, repository).await?.into_iter().map(of).collect())
}

/// Why a check waits for a look.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Because {
    /// It had no look.
    New,
    /// The text of the rule changed after the last look.
    Rule,
    /// The package changed after the last look.
    Code,
    /// The looks were only about changes, and the package did not change for some time. So it has a look at all of it.
    Full,
}

/// The last `suspect` look of a check.
#[derive(Debug, Serialize, TS)]
pub struct LastLook {
    #[ts(type = "string")]
    pub at: DateTime<Utc>,
    /// The commit that it read.
    pub commit: String,
    pub model: Option<String>,
    /// How near the package is to the goal of the rule, and the weakest thing in it.
    pub opinion: String,
}

/// What repolice knows of a check, for the page of its package.
#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PackageLook {
    pub check: CheckOf,
    pub last: Option<LastLook>,
    /// With none, it waits for no look, and no AI does one.
    pub because: Option<Because>,
    /// When the package or the rule changed.
    #[ts(type = "string")]
    pub changed_at: DateTime<Utc>,
}

/// The checks of one package.
pub async fn of_package(
    database: &PgPool,
    repository: &str,
    package: &str,
) -> Result<Vec<PackageLook>, Failure> {
    let checks = all(database, repository).await?;
    let db = &mut *database.acquire().await?;
    let rows = rows(db, repository).await?;
    let part = json!({ "package": package });
    let before = job_queue::completed(db, repository, &[Kind::Suspect.name()], &part).await?;
    let mut looks = vec![];
    for check in checks.into_iter().filter(|check| check.package == package) {
        let is_same = |of: &Check| of.rule == check.rule && of.package == check.package;
        let Some(row) = rows.iter().find(|row| is_same(&row.check)) else { continue };
        let mut last = None;
        for job in before.iter().rev() {
            let task = Task::of(job)?;
            // An old look has another form.
            let answer = job.result.clone().map(serde_json::from_value).and_then(Result::ok);
            let (Some(at), Some(Answer::Found(found))) = (job.finished_at, answer) else {
                continue;
            };
            if is_same(&task.check) {
                last = Some((at, task, found.opinion));
                break;
            }
        }
        let because = match &last {
            _ if check.look == Step::Done => None,
            None => Some(Because::New),
            Some((_, task, _)) if task.check.rule_hash != row.check.rule_hash => {
                Some(Because::Rule)
            }
            Some((_, task, _)) if task.check.package_hash != row.check.package_hash => {
                Some(Because::Code)
            }
            Some(_) => Some(Because::Full),
        };
        let last = last.map(|(at, task, opinion)| LastLook {
            at,
            commit: task.commit,
            model: task.model,
            opinion,
        });
        looks.push(PackageLook { check, last, because, changed_at: row.changed_at });
    }
    Ok(looks)
}

/// A task that an AI has now.
pub struct Taken {
    /// The number of its job.
    pub id: i64,
    pub kind: Kind,
    pub ticket: String,
    pub task: Task,
    /// The reports of a review. For a check of what changed: the open reports of the rule and the package.
    pub reports: Vec<Report>,
}

/// Saves the checks of a commit, which are all those of the repository: the number of those that need a new look. They are new, or a
/// hash changed, or the package is quiet and only its changes had a look. It is quiet when it did not change for `full_after_hours`.
///
/// A check has two hashes of its package: with the tests and without them. `skip_test_changes` says which one this push compares. With
/// no new look, the two stay as they are: so a later push that compares the other one still sees a change of only tests.
///
/// The checks of a rule or a package that is not there now go away. So do all their tasks, also those that an AI has, and their open
/// reports close: no task can look at them again.
pub async fn push(
    database: &PgPool,
    repository: &str,
    Push {
        full_after_hours,
        skip_test_changes,
        product_hashes,
        batching,
        checks: Checks { commit, checks },
    }: &Push,
) -> Result<u64, Failure> {
    // A repository with no rule or no package is a mistake, and no reason to close all its reports.
    if checks.is_empty() {
        return Ok(0);
    }
    let texts = |of: fn(&Check) -> &String| checks.iter().map(of).cloned().collect::<Vec<_>>();
    let (rules, packages) = (texts(|check| &check.rule), texts(|check| &check.package));
    let products: Vec<_> = packages
        .iter()
        .map(|package| product_hashes.get(package).cloned().unwrap_or_default())
        .collect();
    let batches: Vec<_> =
        checks.iter().map(|check| batching.of(&check.rule, &check.package)).collect();
    let mut change = database.begin().await?;
    hold(&mut change, repository).await?;
    let changed = sqlx::query!(
        "INSERT INTO checks AS old (repository, commit, rule, package, rule_hash, package_hash, batch, product_hash)
           SELECT $1, $2, * FROM UNNEST($3::TEXT[], $4::TEXT[], $5::TEXT[], $6::TEXT[], $7::TEXT[], $8::TEXT[])
           ON CONFLICT (repository, rule, package) DO UPDATE SET rule_hash = excluded.rule_hash, package_hash = excluded.package_hash,
               product_hash = excluded.product_hash,
               changed_at = now(), suspected_by = DEFAULT, hinted_by = DEFAULT, had_difference = DEFAULT, is_full = DEFAULT
             WHERE old.rule_hash <> excluded.rule_hash
               OR CASE WHEN $9 AND old.product_hash <> '' THEN old.product_hash <> excluded.product_hash
                       ELSE old.package_hash <> excluded.package_hash END",
        repository,
        commit,
        &rules,
        &packages,
        &texts(|check| &check.rule_hash),
        &texts(|check| &check.package_hash),
        &batches,
        &products,
        skip_test_changes,
    )
    .execute(&mut *change)
    .await?;
    sqlx::query!(
        "DELETE FROM checks WHERE repository = $1 AND (rule, package) NOT IN (SELECT * FROM UNNEST($2::TEXT[], $3::TEXT[]))",
        repository,
        &rules,
        &packages,
    )
    .execute(&mut *change)
    .await?;
    // Another batch needs no new look. And a check of before the second hash, whose package is the same with its tests, gets this hash.
    sqlx::query!(
        "UPDATE checks SET batch = sent.batch, product_hash = COALESCE(NULLIF(product_hash, ''), sent.hash)
           FROM UNNEST($2::TEXT[], $3::TEXT[], $4::TEXT[], $5::TEXT[]) AS sent (rule, package, batch, hash)
           WHERE repository = $1 AND checks.rule = sent.rule AND checks.package = sent.package",
        repository,
        &rules,
        &packages,
        &batches,
        &products,
    )
    .execute(&mut *change)
    .await?;
    // The code of a check that did not change is the same at this commit, and the rest of the repository is newer.
    sqlx::query!("UPDATE checks SET commit = $2 WHERE repository = $1", repository, commit)
        .execute(&mut *change)
        .await?;
    let quiet = sqlx::query!(
        "UPDATE checks SET suspected_by = DEFAULT, hinted_by = DEFAULT, had_difference = DEFAULT, is_full = true
           WHERE repository = $1 AND had_difference AND changed_at <= now() - make_interval(hours => $2)",
        repository,
        i32::from(*full_after_hours),
    )
    .execute(&mut *change)
    .await?;
    let is_gone = |old: &Check| !checks.iter().any(|check| is_same_pair(check, old));
    // Also the tasks that an AI has: its answer would add reports that no task can look at again, or open a closed one.
    let mut tasks = open(&mut change, repository, &EVERY).await?;
    tasks.retain(|open| is_gone(&open.task.check));
    let tasks: Vec<_> = tasks.iter().map(|open| open.id).collect();
    job_queue::remove(&mut change, &tasks).await?;
    close_gone(&mut change, repository, commit).await?;
    change.commit().await?;
    Ok(changed.rows_affected() + quiet.rows_affected())
}

/// Closes the open reports whose rule and package are in no check.
async fn close_gone(db: &mut PgConnection, repository: &str, commit: &str) -> Result<(), Failure> {
    sqlx::query!(
        "UPDATE reports SET state = 'closed', level = NULL, why = $2, reviewed_at = now()
           WHERE repository = $1 AND state IN ('initial', 'right')
             AND NOT EXISTS (
               SELECT FROM checks
                 WHERE checks.repository = $1 AND checks.rule = reports.rule AND checks.package = reports.package)",
        repository,
        format!("repolice does not look at this package with this rule at the commit {commit}."),
    )
    .execute(db)
    .await?;
    Ok(())
}

fn is_same_pair(a: &Check, b: &Check) -> bool {
    a.rule == b.rule && a.package == b.package
}

/// A task that has no end.
struct Open {
    id: i64,
    kind: Kind,
    task: Task,
    /// If an AI has it.
    is_taken: bool,
}

impl Open {
    /// What its reports wait for. A look has none.
    fn waits(&self) -> Option<Waits> {
        match self.kind {
            Kind::Suspect | Kind::Hint => None,
            Kind::Decide => Some(Waits::Decision),
            Kind::Review if self.task.before.is_empty() => Some(Waits::First),
            Kind::Review => Some(Waits::Second),
        }
    }
}

/// The tasks with these names that have no end.
async fn open(
    db: &mut PgConnection,
    repository: &str,
    names: &[&str],
) -> Result<Vec<Open>, Failure> {
    let jobs = job_queue::open(db, repository, names).await?;
    let open = |job: &Job| {
        Ok(Open {
            id: job.id,
            kind: Kind::of(&job.name)?,
            task: Task::of(job)?,
            is_taken: job.lock_token.is_some(),
        })
    };
    jobs.iter().map(open).collect()
}

/// The looks of this model that ended with no answer. A look of a cancelled agent is none of them: `release` deletes it.
async fn failed(
    db: &mut PgConnection,
    repository: &str,
    model: &str,
) -> Result<Vec<Task>, Failure> {
    let of_model = json!({ "model": model });
    let jobs = job_queue::failed(db, repository, &LOOKS, &of_model).await?;
    jobs.iter().map(Task::of).collect()
}

/// The `review` and `decide` tasks that have no end.
async fn open_reviews(db: &mut PgConnection, repository: &str) -> Result<Vec<Open>, Failure> {
    open(db, repository, &[Kind::Review.name(), Kind::Decide.name()]).await
}

/// The reports in the open `review` and `decide` tasks of a repository, and what each one waits for.
pub async fn waiting(database: &PgPool, repository: &str) -> Result<Vec<(i64, Waits)>, Failure> {
    let open = open_reviews(&mut *database.acquire().await?, repository).await?;
    let reports = open.into_iter().filter_map(|open| Some((open.waits()?, open.task.reports)));
    let reports =
        reports.flat_map(|(waits, reports)| reports.into_iter().map(move |report| (report, waits)));
    Ok(reports.collect())
}

/// What the two reviews say of a report in an open `decide` task. With no such task, it is empty.
pub async fn two_reviews(
    database: &PgPool,
    repository: &str,
    report: i64,
) -> Result<Vec<Review>, Failure> {
    let db = &mut *database.acquire().await?;
    let open = open(db, repository, &[Kind::Decide.name()]).await?;
    let place = |task: &Task| task.reports.iter().position(|id| *id == report);
    let Some((task, at)) = open.iter().find_map(|open| Some((&open.task, place(&open.task)?)))
    else {
        return Ok(vec![]);
    };
    // The `decide` task does not have the models. The second review before it has the two.
    let Check { rule, package, .. } = &task.check;
    let part = json!({ "rule": rule, "package": package, "reports": [report] });
    let before = job_queue::completed(db, repository, &[Kind::Review.name()], &part).await?;
    let models = match before.last().map(Task::of).transpose()? {
        Some(second) => [second.reviewed_by, second.model],
        None => [None, None],
    };
    let reviews = task.before.iter().zip(models).filter_map(|(outcomes, model)| {
        let (verdict, why, level) = outcomes.get(at)?.parts();
        Some(Review { verdict, level, why: why.to_owned(), model })
    });
    Ok(reviews.collect())
}

/// The next look of this model: a check that waits for its `suspect` look, or for a hint the check with the fewest looks. The checks
/// that this model failed come last. With `only`: a look at this rule and package, when it is for this model.
async fn look(
    db: &mut PgConnection,
    repository: &str,
    kind: Kind,
    model: &str,
    only: Option<&Check>,
) -> Result<Option<NewJob>, Failure> {
    let running = open(db, repository, &LOOKS).await?;
    let failed = failed(db, repository, model).await?;
    let is_hint = kind == Kind::Hint;
    let mut rows = rows(db, repository).await?;
    rows.retain(|row| {
        row.is_for(kind, model, &running, &failed)
            && only.is_none_or(|only| is_same_pair(&row.check, only))
    });
    let next = rows.into_iter().min_by_key(|row| {
        // A look that runs counts too. If not, all the agents that ask at the same time look at one check.
        let runs = running.iter().filter(|open| open.task.check == row.check).count();
        let looks = row.hinted_by.len() + usize::from(row.suspected_by.is_some()) + runs;
        // A change comes before a package that is quiet, and then the one that waits for the longest time.
        let fewest = if is_hint { looks } else { 0 };
        (row.failures(&failed) > 0, fewest, row.is_full, row.changed_at)
    });
    let Some(Row { commit, check, is_full, is_new, .. }) = next else { return Ok(None) };
    let base = if is_full || is_new {
        None
    } else {
        let Check { rule, package, rule_hash, .. } = &check;
        let same =
            json!({ "rule": rule, "package": package, "rule_hash": rule_hash, "model": model });
        let before = job_queue::completed(db, repository, &LOOKS, &same).await?;
        let before = before.iter().map(Task::of).collect::<Result<Vec<_>, _>>()?;
        // A model that gave a hint at these hashes and then does the `suspect` look reads the same change again, and not an empty one.
        before.into_iter().rfind(|last| last.check != check).map(|last| last.commit)
    };
    let model = Some(model.to_owned());
    let task = Task {
        commit,
        check,
        reports: vec![],
        before: vec![],
        reviewed_by: None,
        model,
        base,
        batch: None,
    };
    // The same model can look again at the same hashes, for example after it stopped. So the key has the time.
    Ok(Some(task.job(kind, Utc::now().timestamp_micros())?))
}

/// Gives the next task of one of `kinds` to `person`, whose AI is `model`: the two come from `models.rs`. With it come the tasks of
/// the same kind that wait for the same rule and package, and in its batch. With none, the list is empty.
pub async fn take(
    database: &PgPool,
    repository: &str,
    kinds: &[Kind],
    model: &str,
    person: &str,
) -> Result<Vec<Taken>, Failure> {
    let mut change = database.begin().await?;
    // No push comes between the tasks of a batch, so they all have the same commit.
    hold(&mut change, repository).await?;
    let mut taken = vec![];
    if let Some(first) = take_one(&mut change, repository, kinds, model, person, None).await? {
        let mut checks = vec![first.task.check.clone()];
        checks.extend(batch(&mut change, repository, &first.task.check).await?);
        let kind = [first.kind];
        taken.push(first);
        for check in &checks {
            // A check can have more than one review: a look found more places while the first one waited.
            while let Some(task) =
                take_one(&mut change, repository, &kind, model, person, Some(check)).await?
            {
                taken.push(task);
            }
        }
    }
    let batch = match &taken[..] {
        [first, _, ..] => Some(folder(&first.ticket)),
        _ => None,
    };
    for Taken { ticket, task, .. } in &mut taken {
        task.batch.clone_from(&batch);
        job_queue::set_data(&mut change, ticket, &serde_json::to_value(task)?).await?;
    }
    // Also with no task: it ended the tasks whose lock ended.
    change.commit().await?;
    Ok(taken)
}

/// The other checks of the batch of a check. It has only their names, and no hash.
async fn batch(
    db: &mut PgConnection,
    repository: &str,
    Check { rule, package, .. }: &Check,
) -> Result<Vec<Check>, Failure> {
    let others = sqlx::query_as!(
        Check,
        "SELECT other.rule, other.package, other.rule_hash, other.package_hash
           FROM checks AS one JOIN checks AS other ON other.repository = one.repository AND other.batch = one.batch
           WHERE one.repository = $1 AND one.rule = $2 AND one.package = $3
             AND (other.rule, other.package) <> (one.rule, one.package)
           ORDER BY other.package, other.rule",
        repository,
        rule,
        package,
    );
    Ok(others.fetch_all(db).await?)
}

/// The next task. With `only`: one that is about this rule and package.
async fn take_one(
    db: &mut PgConnection,
    repository: &str,
    kinds: &[Kind],
    model: &str,
    person: &str,
    only: Option<&Check>,
) -> Result<Option<Taken>, Failure> {
    let names: Vec<_> = kinds.iter().map(|kind| kind.name()).collect();
    let source = async |db: &mut PgConnection| match kinds.iter().find(|kind| kind.is_look()) {
        Some(kind) => look(db, repository, *kind, model, only).await,
        None => Ok(None),
    };
    let has = only.map(|Check { rule, package, .. }| json!({ "rule": rule, "package": package }));
    // The same model makes the same mistake again, so it does not do the second review of its own one.
    let has_not = json!({ "reviewed_by": model });
    let which = Which { names: &names, has: has.as_ref(), has_not: Some(&has_not) };
    let job = job_queue::take(db, repository, which, person, LOCK, source).await?;
    let Some(job) = job else { return Ok(None) };
    let mut task = Task::of(&job)?;
    let ticket = job.lock_token.ok_or("a job that was taken has no token")?;
    let kind = Kind::of(&job.name)?;
    task.model = Some(model.to_owned());
    // The code can change while a review waits.
    if !kind.is_look()
        && let Some(row) = now(db, repository, &task.check).await?
    {
        (task.commit, task.check) = (row.commit, row.check);
    }
    let reports = if task.base.is_some() {
        sqlx::query_as!(
            Report,
            r#"SELECT id, rule, package, file, code, sentence, fact, state, why, level AS "level: Level" FROM reports
               WHERE repository = $1 AND rule = $2 AND package = $3 AND state IN ('initial', 'right')
               ORDER BY id"#,
            repository,
            task.check.rule,
            task.check.package,
        )
        .fetch_all(&mut *db)
        .await?
    } else {
        sqlx::query_as!(
            Report,
            r#"SELECT id, rule, package, file, code, sentence, fact, state, why, level AS "level: Level" FROM reports
               WHERE id = ANY($1) ORDER BY array_position($1, id)"#,
            &task.reports,
        )
        .fetch_all(&mut *db)
        .await?
    };
    task.reports = reports.iter().map(|report| report.id).collect();
    Ok(Some(Taken { id: job.id, kind, ticket, task, reports }))
}

/// The name of the folder of a task, which the AI has on its computer. Another AI that gets the same task later has another ticket, and
/// so another folder.
pub fn folder(ticket: &str) -> String {
    ticket.chars().take(12).collect()
}

/// If a person stopped the tasks of the repository.
pub async fn is_paused(database: &PgPool, repository: &str) -> Result<bool, Failure> {
    Ok(job_queue::is_paused(&mut *database.acquire().await?, repository).await?)
}

/// A task that has its end now.
pub struct Ended {
    /// What happened to the answer.
    pub said: &'static str,
    /// What the AI did and what is left for it, in one line for the AI that started it.
    pub line: String,
    pub still: Still,
}

/// What an AI still has after the end of a task.
pub struct Still {
    /// The name of the folder of the task, and of those that the AI took with it.
    pub folder: String,
    /// How many of these tasks have no end.
    pub tasks: usize,
}

/// What is left to do in a queue, for an AI of one model.
#[derive(Default)]
pub struct Left {
    /// The checks that wait for a `suspect` look, which moves them to their reviews.
    pub wait: usize,
    /// Those of them that this model failed too often.
    pub failed: usize,
    /// The checks for which this model can give a hint.
    pub hints: usize,
    /// The reviews that wait.
    pub reviews: usize,
    /// Those of them whose first review is of this model.
    pub second_reviews: usize,
    /// The `decide` tasks that wait.
    pub decides: usize,
}

impl Left {
    /// How many tasks of this kind this model can have now.
    const fn count(&self, kind: Kind) -> usize {
        match kind {
            Kind::Suspect => self.wait - self.failed,
            Kind::Hint => self.hints,
            Kind::Review => self.reviews - self.second_reviews,
            Kind::Decide => self.decides,
        }
    }

    /// The same as a sentence for the AI.
    fn ready(&self, kind: Kind) -> String {
        let count = self.count(kind);
        let kind = kind.name();
        match count {
            0 => format!("No other {kind} task is ready for you now."),
            1 => format!("1 more {kind} task is ready for you."),
            _ => format!("{count} more {kind} tasks are ready for you."),
        }
    }
}

/// What is left to do, for an AI of the model `model`.
pub async fn left(db: &mut PgConnection, repository: &str, model: &str) -> Result<Left, Failure> {
    let running = open(db, repository, &LOOKS).await?;
    let failed = failed(db, repository, model).await?;
    let rows = rows(db, repository).await?;
    let looks = |kind| rows.iter().filter(|row| row.is_for(kind, model, &running, &failed)).count();
    let wait = rows.iter().filter(|row| row.waits(&running)).count();
    let waiting = async |db: &mut PgConnection, kind: Kind| {
        let (queue, name) = (Some(repository.to_owned()), Some(kind.name().to_owned()));
        let filter = Filter { queue, name, find: None };
        jobs(db, &filter, Some(State::Waiting), 0, i64::MAX).await
    };
    let reviews = waiting(db, Kind::Review).await?;
    Ok(Left {
        wait,
        failed: wait - looks(Kind::Suspect),
        hints: looks(Kind::Hint),
        reviews: reviews.len(),
        second_reviews: reviews.iter().filter(|job| job.data["reviewed_by"] == model).count(),
        decides: waiting(db, Kind::Decide).await?.len(),
    })
}

/// How many tasks of this kind `take` can give to this model now, one at a time. A paused queue gives none.
pub async fn can_take(
    database: &PgPool,
    repository: &str,
    kind: Kind,
    model: &str,
) -> Result<usize, Failure> {
    if is_paused(database, repository).await? {
        return Ok(0);
    }
    Ok(left(&mut *database.acquire().await?, repository, model).await?.count(kind))
}

/// Saves the answer of a task and says so, or says why it is refused.
pub async fn done(
    database: &PgPool,
    ticket: &str,
    answer: &Answer,
) -> Result<Result<Ended, String>, Failure> {
    let mut change = database.begin().await?;
    // In the order of `push`, which can end this task. If not, each one can wait for the other.
    if let Some(repository) = job_queue::queue_of(&mut change, ticket).await? {
        hold(&mut change, &repository).await?;
    }
    let Some(job) = job_queue::locked(&mut change, ticket).await? else {
        return Ok(Err(NO_TICKET.to_owned()));
    };
    let task = Task::of(&job)?;
    let kind = Kind::of(&job.name)?;
    if let Err(why) = check(kind, &task, answer) {
        return Ok(Err(why));
    }
    let (did, count, thing) = match answer {
        Answer::Found(found) => ("found", found.places.len(), "place"),
        Answer::Outcomes(outcomes) if kind == Kind::Decide => {
            ("decided on", outcomes.len(), "report")
        }
        Answer::Outcomes(outcomes) => ("reviewed", outcomes.len(), "report"),
    };
    let s = if count == 1 { "" } else { "s" };
    let Check { rule, package, .. } = &task.check;
    let this = format!("Done: {did} {count} {thing}{s} in {package} (rule {rule}).");
    let (model, batch) = (task.model.clone().unwrap_or_default(), task.batch.clone());
    let said = match answer {
        Answer::Found(found) => {
            if looked(&mut change, &job, &task, found).await? {
                SAVED
            } else {
                OLD_LOOK
            }
        }
        Answer::Outcomes(outcomes) => {
            if reviewed(&mut change, &job, task, outcomes).await? {
                SAVED
            } else {
                OLD_REVIEW
            }
        }
    };
    job_queue::complete(&mut change, ticket, &serde_json::to_value(answer)?).await?;
    let still = still(&mut change, &job.queue, ticket, batch).await?;
    let line = format!("{this} {}", left(&mut change, &job.queue, &model).await?.ready(kind));
    change.commit().await?;
    Ok(Ok(Ended { said, line, still }))
}

/// What an AI still has after the end of the task of `ticket`.
async fn still(
    db: &mut PgConnection,
    repository: &str,
    ticket: &str,
    batch: Option<String>,
) -> Result<Still, Failure> {
    let Some(batch) = batch else { return Ok(Still { folder: folder(ticket), tasks: 0 }) };
    let jobs = job_queue::open(db, repository, &EVERY).await?;
    // A task that came back keeps the old batch in its data, but no AI has it.
    let has = |job: &&Job| job.lock_token.is_some() && job.data["batch"] == *batch;
    Ok(Still { tasks: jobs.iter().filter(has).count(), folder: batch })
}

/// Saves the places of a look as reports, and adds a review when it is time. `false`: the look does not count, because it is not
/// about the code that the check has now, or it is about a change and a full look is due.
///
/// A `suspect` look adds a review of the initial reports of the rule and the package, also those of hints, and of the reports that need
/// a review again: this is how a report closes after a change of the code or a judgement. After it, only the new places of a look have
/// a review. A report that is in an open `review` or `decide` task stays there, and is in no second one.
async fn looked(
    db: &mut PgConnection,
    job: &Job,
    task: &Task,
    Found { places, touched, .. }: &Found,
) -> Result<bool, Failure> {
    let repository = &*job.queue;
    let Check { rule, package, .. } = &task.check;
    let is_suspect = Kind::of(&job.name)? == Kind::Suspect;
    let (found, new) = save(db, repository, &task.check, places).await?;
    // A hint moves nothing. A look that does not count says this too: the next look can be only about what changed after it.
    if is_suspect {
        let is_change = task.base.is_some();
        let seen =
            if is_change { touched.clone().unwrap_or_default() } else { [&*found, &*new].concat() };
        sqlx::query!(
            "UPDATE reports SET needs_review = true
               WHERE repository = $1 AND rule = $2 AND package = $3 AND state IN ('initial', 'right') AND (id = ANY($4)) = $5",
            repository,
            task.check.rule,
            task.check.package,
            &seen,
            is_change,
        )
        .execute(&mut *db)
        .await?;
    }
    if is_suspect {
        // Also when it does not count: the next look can be about what changed after it.
        sqlx::query!(
            "UPDATE checks SET is_new = false WHERE repository = $1 AND rule = $2 AND package = $3",
            repository,
            rule,
            package,
        )
        .execute(&mut *db)
        .await?;
    }
    let Some(row) = now(db, repository, &task.check).await? else { return Ok(false) };
    let counts = row.check == task.check && !(row.is_full && task.base.is_some());
    let moves = counts && is_suspect && row.suspected_by.is_none();
    if counts {
        // The model of a hint goes to the list of hints, and that of the `suspect` look to its own column.
        sqlx::query!(
            "UPDATE checks SET suspected_by = CASE WHEN $5 THEN $4 ELSE suspected_by END,
                 hinted_by = CASE WHEN $5 THEN hinted_by ELSE array_append(hinted_by, $4) END,
                 had_difference = had_difference OR ($5 AND $6)
               WHERE repository = $1 AND rule = $2 AND package = $3",
            repository,
            rule,
            package,
            task.model,
            moves,
            task.base.is_some(),
        )
        .execute(&mut *db)
        .await?;
        // A closed report comes back when its line is found again: a correction or a judgement can go away. A wrong one comes back
        // only when the text of the rule is also another one than at its verdict.
        sqlx::query!(
            "UPDATE reports SET needs_review = true
               WHERE id = ANY($1) AND (state = 'closed' OR (state = 'wrong' AND rule_hash IS DISTINCT FROM $2))",
            &found,
            task.check.rule_hash,
        )
        .execute(&mut *db)
        .await?;
    }
    let mut reports = if moves {
        sqlx::query_scalar!(
            "SELECT id FROM reports
               WHERE repository = $1 AND rule = $2 AND package = $3 AND (state = 'initial' OR needs_review)
               ORDER BY id",
            repository,
            task.check.rule,
            task.check.package,
        )
        .fetch_all(&mut *db)
        .await?
    } else if row.suspected_by.is_some() {
        new
    } else {
        vec![]
    };
    let reviews = open_reviews(db, repository).await?;
    reports.retain(|report| !reviews.iter().any(|open| open.task.reports.contains(report)));
    if !reports.is_empty() {
        add_after(db, job, Kind::Review, &Task::review(row.commit, row.check, reports)).await?;
    }
    Ok(counts)
}

/// Adds the task that comes after the end of `job`. There is at most one.
async fn add_after(
    db: &mut PgConnection,
    job: &Job,
    kind: Kind,
    task: &Task,
) -> Result<(), Failure> {
    let new = task.job(kind, format_args!("after {}", job.id))?;
    job_queue::add(db, &job.queue, &[new]).await?;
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
    for place in places {
        let Place { file, code, rule: sentence, fact } = place;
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
/// `decide` task for the other reports. `false`: a newer review has the same reports, so this answer stays only in its job.
/// This is rare: the two hours of the last attempt ended, so the task was not open, a look put its reports in a new review, and then
/// the answer came, before a `take` closed the task.
///
/// The code can change while an AI has the task. Its answer counts. But a look at the newer code can say that one of its reports needs
/// a review, and this task did not read that code: so such a report has a new review after it.
async fn reviewed(
    db: &mut PgConnection,
    job: &Job,
    task: Task,
    outcomes: &[Outcome],
) -> Result<bool, Failure> {
    let pair = json!({ "rule": task.check.rule, "package": task.check.package });
    for newer in job_queue::after(db, &job.queue, job.id, Kind::Review.name(), &pair).await? {
        if Task::of(&newer)?.reports.iter().any(|report| task.reports.contains(report)) {
            return Ok(false);
        }
    }
    let kind = Kind::of(&job.name)?;
    if kind == Kind::Review && task.before.is_empty() {
        let (before, reviewed_by) = (vec![outcomes.to_vec()], task.model.clone());
        let second = Task { before, reviewed_by, model: None, batch: None, ..task };
        add_after(db, job, Kind::Review, &second).await?;
        return Ok(true);
    }
    let first = if kind == Kind::Review { task.before.first() } else { None };
    let newer = now(db, &job.queue, &task.check).await?.filter(|row| row.check != task.check);
    let mut again = vec![];
    let (mut reports, mut one, mut two) = (vec![], vec![], vec![]);
    for (at, (report, outcome)) in task.reports.iter().zip(outcomes).enumerate() {
        match first.and_then(|first| first.get(at)) {
            Some(other) if discriminant(other) != discriminant(outcome) => {
                reports.push(*report);
                one.push(other.clone());
                two.push(outcome.clone());
            }
            other => {
                let outcome = other.map_or(outcome, |other| higher(other, outcome));
                if review(db, *report, &task.check.rule_hash, outcome, newer.is_some()).await? {
                    again.push(*report);
                }
            }
        }
    }
    if let Some(Row { commit, check, .. }) = newer
        && !again.is_empty()
    {
        add_after(db, job, Kind::Review, &Task::review(commit, check, again)).await?;
    }
    if !reports.is_empty() {
        let decide = Task {
            reports,
            before: vec![one, two],
            reviewed_by: None,
            model: None,
            batch: None,
            ..task
        };
        add_after(db, job, Kind::Decide, &decide).await?;
    }
    Ok(true)
}

/// Saves the verdict on a report: if the report still needs a review. Only a review of old code leaves this as it was. `rule_hash` is
/// the text of the rule that the review read.
async fn review(
    db: &mut PgConnection,
    report: i64,
    rule_hash: &str,
    outcome: &Outcome,
    is_old: bool,
) -> Result<bool, Failure> {
    let (state, why, level) = outcome.parts();
    let needs_review = sqlx::query_scalar!(
        "UPDATE reports SET state = $2, why = $3, rule_hash = $4, reviewed_at = now(), needs_review = needs_review AND $5,
               level = $6
           WHERE id = $1 RETURNING needs_review",
        report,
        state as Verdict,
        why,
        rule_hash,
        is_old,
        level as Option<Level>,
    )
    .fetch_optional(db)
    .await?;
    Ok(needs_review.unwrap_or_default())
}

/// If the last push of the repository had this package. With none: if the repository has checks.
pub async fn is_known(
    database: &PgPool,
    repository: &str,
    package: Option<&str>,
) -> Result<bool, Failure> {
    let is_known = sqlx::query_scalar!(
        r#"SELECT EXISTS (
             SELECT FROM checks WHERE repository = $1 AND ($2::TEXT IS NULL OR package = $2)) AS "is_known!""#,
        repository,
        package,
    );
    Ok(is_known.fetch_one(database).await?)
}

/// The checked reports of a repository that are open, and how many reports wait for a review.
pub async fn checked(
    database: &PgPool,
    repository: &str,
    package: Option<&str>,
) -> Result<(Vec<Report>, i64), Failure> {
    let reports = sqlx::query_as!(
        Report,
        r#"SELECT id, rule, package, file, code, sentence, fact, state, why, level AS "level: Level" FROM reports
           WHERE repository = $1 AND state = 'right' AND ($2::TEXT IS NULL OR package = $2)
           ORDER BY package, array_position(ARRAY['user', 'conflict', 'later'], level), rule, file, id"#,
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

/// Gives a task back, for another AI. A look ends, and its check still needs one.
pub async fn fail(
    database: &PgPool,
    ticket: &str,
    why: &str,
) -> Result<Result<Still, String>, Failure> {
    let mut change = database.begin().await?;
    let Some(job) = job_queue::locked(&mut change, ticket).await? else {
        return Ok(Err(NO_TICKET.to_owned()));
    };
    job_queue::fail(&mut change, ticket, why).await?;
    let still = still(&mut change, &job.queue, ticket, Task::of(&job)?.batch).await?;
    change.commit().await?;
    Ok(Ok(still))
}

/// Frees the task `number` of a cancelled agent. `false`: no AI has it now.
pub async fn release(database: &PgPool, repository: &str, number: i64) -> Result<bool, Failure> {
    let mut change = database.begin().await?;
    let freed = job_queue::release(&mut change, repository, number).await?;
    if let Some(job) = &freed
        && LOOKS.contains(&&*job.name)
    {
        // It was for one model. Its check still needs a look, so the next model that asks gets a new job.
        job_queue::remove(&mut change, &[job.id]).await?;
    }
    change.commit().await?;
    Ok(freed.is_some())
}

/// Checks the form of an answer. A hint has the same form as a `suspect` task, and nobody reads its `touched`.
fn check(kind: Kind, task: &Task, answer: &Answer) -> Result<(), String> {
    let filled = |texts: &[&String]| {
        let empty = texts.iter().any(|text| text.trim().is_empty());
        if empty { Err("A text of the answer is empty.".to_owned()) } else { Ok(()) }
    };
    match (kind.is_look(), answer) {
        (true, Answer::Found(Found { summary, opinion, places, touched })) => {
            // An AI that must explain the package and judge it cannot skip reading it.
            filled(&[summary, opinion])?;
            if task.base.is_some() && touched.is_none() {
                return Err(NO_TOUCHED.to_owned());
            }
            let mut touched = touched.iter().flatten();
            if let Some(number) = touched.find(|number| !task.reports.contains(number)) {
                return Err(format!(
                    "`touched` has {number}, and no report of `Open reports` in your task has this number."
                ));
            }
            places
                .iter()
                .try_for_each(|place| filled(&[&place.file, &place.code, &place.rule, &place.fact]))
        }
        (true, Answer::Outcomes(_)) => Err("A suspect or a hint task needs `found`.".to_owned()),
        (false, Answer::Outcomes(outcomes)) => {
            let asked = task.reports.len();
            if asked != outcomes.len() {
                let sent = outcomes.len();
                return Err(format!("The task has {asked} reports, and you sent {sent} outcomes."));
            }
            for (at, outcome) in outcomes.iter().enumerate() {
                let (Outcome::Right(why, _) | Outcome::Wrong(why) | Outcome::Closed(why)) = outcome;
                filled(&[why])?;
                if matches!(outcome, Outcome::Right(_, None)) {
                    return Err(format!(
                        "The outcome {} is `right` and has no `level`. Each `right` needs one next to it, such as \
                         {{ \"right\": \"…\", \"level\": \"later\" }}. {LEVELS}",
                        at + 1
                    ));
                }
            }
            Ok(())
        }
        (false, Answer::Found(_)) => Err("A review task needs `outcomes`.".to_owned()),
    }
}

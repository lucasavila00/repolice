//! The queue: `push` adds tasks, `take` gives the next one, and `done` saves its answer.
//!
//! The server reads no code. Who pushes finds what changed, and the answer is checked only for its form.

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use sqlx::types::Json;

use crate::answer::Failure;
use crate::secrets::random;

/// A rule to check against a package, with the hashes that git has for them.
#[derive(Deserialize, JsonSchema)]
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

/// A task that an AI has now.
pub struct Taken {
    pub kind: Kind,
    pub ticket: String,
    pub rule: String,
    pub package: String,
    pub commit: String,
    pub places: Vec<Place>,
}

/// A task, for the page.
pub struct Row {
    pub id: i64,
    pub repository: String,
    pub kind: String,
    pub rule: String,
    pub package: String,
    pub taken_by: Option<String>,
    pub taken_at: Option<DateTime<Utc>>,
    pub done_at: Option<DateTime<Utc>>,
    pub places: Option<Json<Vec<Place>>>,
    pub answer: Option<Json<Answer>>,
}

/// Adds a suspect task for each check that the queue never had: the number of new ones.
pub async fn push(
    database: &PgPool,
    repository: &str,
    commit: &str,
    checks: &[Check],
) -> Result<u64, Failure> {
    let list = |of: fn(&Check) -> &String| checks.iter().map(of).cloned().collect::<Vec<_>>();
    let added = sqlx::query!(
        "INSERT INTO tasks (repository, kind, commit, rule, package, rule_hash, package_hash)
           SELECT $1, 'suspect', $2, * FROM UNNEST($3::TEXT[], $4::TEXT[], $5::TEXT[], $6::TEXT[])
           ON CONFLICT DO NOTHING",
        repository,
        commit,
        &list(|check| &check.rule),
        &list(|check| &check.package),
        &list(|check| &check.rule_hash),
        &list(|check| &check.package_hash),
    )
    .execute(database)
    .await?;
    Ok(added.rows_affected())
}

/// Gives the next task to `person`, a review first. A task with no answer is free again after two hours. After a wrong place, the
/// queue gives no task of this text of the rule: the rule must change.
pub async fn take(
    database: &PgPool,
    repository: &str,
    kind: Option<Kind>,
    person: &str,
) -> Result<Option<Taken>, Failure> {
    let task = sqlx::query!(
        r#"UPDATE tasks SET ticket = $1, taken_at = now(), taken_by = $2
             WHERE id = (
               SELECT id FROM tasks AS task
                 WHERE repository = $3 AND kind = COALESCE($4, kind) AND done_at IS NULL
                   AND (taken_at IS NULL OR taken_at < now() - interval '2 hours')
                   AND NOT EXISTS (
                     SELECT FROM tasks AS wrong
                       WHERE wrong.repository = task.repository AND wrong.rule = task.rule
                         AND wrong.rule_hash = task.rule_hash
                         AND wrong.answer @? '$.outcomes[*].wrong')
                 ORDER BY kind, id LIMIT 1 FOR UPDATE SKIP LOCKED)
             RETURNING kind, ticket AS "ticket!", rule, package, commit, places AS "places: Json<Vec<Place>>""#,
        random()?,
        person,
        repository,
        kind.map(Kind::name),
    )
    .fetch_optional(database)
    .await?;
    Ok(task.map(|task| Taken {
        kind: if task.kind == "review" { Kind::Review } else { Kind::Suspect },
        ticket: task.ticket,
        rule: task.rule,
        package: task.package,
        commit: task.commit,
        places: task.places.map_or_else(Vec::new, |places| places.0),
    }))
}

/// Saves the answer of a task, or says why it is refused. The places of a suspect task become a review task.
pub async fn done(
    database: &PgPool,
    ticket: &str,
    answer: Answer,
) -> Result<Result<String, String>, Failure> {
    let mut change = database.begin().await?;
    let task = sqlx::query!(
        r#"SELECT id, places AS "places: Json<Vec<Place>>" FROM tasks
             WHERE ticket = $1 AND done_at IS NULL FOR UPDATE"#,
        ticket,
    )
    .fetch_optional(&mut *change)
    .await?;
    let Some(task) = task else {
        return Ok(Err("No open task has this ticket: it has an answer, or another AI took it after two hours. Call take for the next one.".to_owned()));
    };
    if let Err(why) = check(task.places.as_deref(), &answer) {
        return Ok(Err(why));
    }
    sqlx::query!(
        "UPDATE tasks SET done_at = now(), answer = $1 WHERE id = $2",
        Json(&answer) as _,
        task.id,
    )
    .execute(&mut *change)
    .await?;
    if let Answer::Places(places) = &answer
        && !places.is_empty()
    {
        sqlx::query!(
            "INSERT INTO tasks (repository, kind, rule, package, rule_hash, package_hash, commit, places)
               SELECT repository, 'review', rule, package, rule_hash, package_hash, commit, $1
                 FROM tasks WHERE id = $2",
            Json(places) as _,
            task.id,
        )
        .execute(&mut *change)
        .await?;
    }
    change.commit().await?;
    Ok(Ok("Saved.".to_owned()))
}

/// Checks the form of an answer. `asked` has the places of a review task.
fn check(asked: Option<&Vec<Place>>, answer: &Answer) -> Result<(), String> {
    let filled = |texts: &[&String]| {
        let empty = texts.iter().any(|text| text.trim().is_empty());
        if empty { Err("A text of the answer is empty.".to_owned()) } else { Ok(()) }
    };
    match (asked, answer) {
        (None, Answer::Places(places)) => places
            .iter()
            .try_for_each(|place| filled(&[&place.file, &place.code, &place.rule, &place.fact])),
        (Some(asked), Answer::Outcomes(outcomes)) => {
            if asked.len() != outcomes.len() {
                let (asked, sent) = (asked.len(), outcomes.len());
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
        (None, Answer::Outcomes(_)) => Err("A suspect task needs `places`.".to_owned()),
        (Some(_), Answer::Places(_)) => Err("A review task needs `outcomes`.".to_owned()),
    }
}

/// The newest tasks, for the page: those with no answer first.
pub async fn newest(database: &PgPool) -> Result<Vec<Row>, Failure> {
    let rows = sqlx::query_as!(
        Row,
        r#"SELECT id, repository, kind, rule, package, taken_by, taken_at, done_at,
             places AS "places: Json<Vec<Place>>", answer AS "answer: Json<Answer>"
           FROM tasks ORDER BY done_at DESC NULLS FIRST, taken_at DESC NULLS LAST, id LIMIT 200"#
    );
    Ok(rows.fetch_all(database).await?)
}

//! The log of the calls that can change something: the MCP tools, without `reports`, and the upload of `repolice push`. A call is
//! there also when it fails. Only a person reads it, on the page `/activity`.
//!
//! A row is written after the call and outside its transaction. It has only the fields that `FIELDS` permits, and no text that looks
//! like a ticket, a token or the key of a URL.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sqlx::PgPool;
use ts_rs::TS;

use crate::answer::{Failure, causes};
use crate::models::model_name;

/// The number of calls in one part of the list.
const PAGE: i64 = 50;
/// The most bytes of an input and of an answer.
const MOST: usize = 20_000;
/// The most bytes of a name, such as the repository.
const MOST_OF_NAME: usize = 200;
/// A ticket has 64 characters, a token has 43, and the key of a URL has more.
const SECRET: usize = 43;
/// The fields whose values the log keeps, at each depth. Of another one, it keeps only the name.
const FIELDS: [&str; 24] = [
    "repository",
    "model",
    "kind",
    "number",
    "why",
    "commit",
    "checks",
    "full_after_hours",
    "skip_test_changes",
    "answer",
    "found",
    "outcomes",
    "summary",
    "opinion",
    "places",
    "touched",
    "file",
    "code",
    "rule",
    "fact",
    "right",
    "wrong",
    "closed",
    "level",
];

/// How a call ended.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, TS, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum Ending {
    /// It did what the AI asked.
    Ok,
    /// `take` had no task for this model.
    Empty,
    /// The server understood the call and did not do it.
    Refused,
    /// The input does not have the form of the tool.
    Invalid,
    /// The server failed.
    Error,
}

/// The endings that a person looks at.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Show {
    /// The last three.
    Failed,
    Ok,
    Empty,
    Refused,
    Invalid,
    Error,
}

/// The query string of the page. An absent or empty one is no filter.
#[derive(Clone, Default, Deserialize, Serialize, TS)]
#[ts(optional_fields = nullable)]
pub struct CallFind {
    pub repository: Option<String>,
    pub tool: Option<String>,
    pub model: Option<String>,
    pub show: Option<Show>,
    /// The part of the list: the first one is 1.
    pub page: Option<i64>,
}

/// How many calls of one repository, model, tool and ending there are.
#[derive(Debug, Serialize, TS)]
pub struct CallSum {
    pub repository: Option<String>,
    pub model: Option<String>,
    pub tool: String,
    pub ending: Ending,
    #[ts(type = "number")]
    pub count: i64,
}

/// A call. What is not known is null.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Call {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "string")]
    pub called_at: DateTime<Utc>,
    pub tool: String,
    pub ending: Ending,
    pub repository: Option<String>,
    pub model: Option<String>,
    pub person: Option<String>,
    #[ts(type = "number | null")]
    pub job: Option<i64>,
    /// If the job is still there.
    pub has_job: bool,
    #[ts(type = "unknown")]
    pub input: Value,
    pub said: String,
}

/// One part of the list, the newest call first, and the sums of all the calls.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Calls {
    #[ts(type = "string")]
    pub now: DateTime<Utc>,
    pub sums: Vec<CallSum>,
    pub rows: Vec<Call>,
    #[ts(type = "number")]
    pub page: i64,
    #[ts(type = "number")]
    pub page_size: i64,
}

/// The last `repolice push` of a repository.
#[derive(Debug, Serialize, TS)]
pub struct LastPush {
    #[ts(type = "string")]
    pub at: DateTime<Utc>,
    #[ts(type = "string")]
    pub now: DateTime<Utc>,
    pub commit: String,
}

pub async fn last_push(
    database: &PgPool,
    repository: Option<&String>,
) -> Result<Option<LastPush>, Failure> {
    let last = sqlx::query_as!(
        LastPush,
        r#"SELECT called_at AS at, now() AS "now!", input->>'commit' AS "commit!" FROM calls
             WHERE tool = 'upload' AND ending = 'ok' AND repository = $1 ORDER BY id DESC LIMIT 1"#,
        repository,
    );
    Ok(last.fetch_optional(database).await?)
}

/// A call that did not end: what the log knows from its input.
pub struct Started {
    tool: &'static str,
    repository: Option<String>,
    model: Option<String>,
    person: Option<String>,
    job: Option<i64>,
    input: Map<String, Value>,
}

impl Started {
    /// Reads the raw input, which can have a wrong form. It finds the job of a ticket before the call, which can end the ticket.
    pub async fn new(
        database: &PgPool,
        tool: &'static str,
        person: Option<&str>,
        input: &Map<String, Value>,
    ) -> Self {
        let text = |field: &str| input.get(field).and_then(Value::as_str);
        let name =
            |text: &str| Some(cut(&hide(text), MOST_OF_NAME)).filter(|name| !name.is_empty());
        let mut call = Self {
            tool,
            repository: text("repository").and_then(name),
            model: text("model").and_then(|model| name(&model_name(model))),
            person: person.map(ToOwned::to_owned),
            job: None,
            input: kept_fields(input),
        };
        let (ticket, number) = match tool {
            "done" | "fail" => (text("ticket"), None),
            "release" => (None, input.get("number").and_then(Value::as_i64)),
            _ => return call,
        };
        let job = sqlx::query!(
            "SELECT id, queue, data->>'model' AS model FROM jobs WHERE lock_token = $1 OR (id = $2 AND queue = $3)",
            ticket,
            number,
            text("repository"),
        );
        match job.fetch_optional(database).await {
            Ok(Some(job)) => {
                (call.job, call.repository, call.model) =
                    (Some(job.id), Some(job.queue), job.model);
            }
            Ok(None) => {}
            Err(error) => eprintln!("repolice error: the job of a call: {}", causes(&error)),
        }
        call
    }

    /// Writes the row. `said` is what the log keeps of the answer. The call is done, so an error here goes only to the log of the
    /// server.
    pub async fn ended(mut self, database: &PgPool, ending: Ending, said: &str, job: Option<i64>) {
        if ending == Ending::Ok && self.input.contains_key("answer") {
            self.input.insert("answer".to_owned(), "in the job".into());
        }
        let mut input = Value::Object(self.input);
        let text = input.to_string();
        if text.len() > MOST {
            input = cut(&text, MOST).into();
        }
        let row = sqlx::query!(
            "INSERT INTO calls (tool, ending, repository, model, person, job, input, said)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            self.tool,
            ending as Ending,
            self.repository,
            self.model,
            self.person,
            job.or(self.job),
            input,
            cut(&hide(said), MOST),
        );
        if let Err(error) = row.execute(database).await {
            eprintln!("repolice error: the log of the calls: {}", causes(&error));
        }
    }
}

fn kept_fields(input: &Map<String, Value>) -> Map<String, Value> {
    let field = |(name, value): (&String, &Value)| {
        if FIELDS.contains(&&**name) {
            (name.clone(), kept(value))
        } else {
            (cut(&hide(name), MOST_OF_NAME), "not saved".into())
        }
    };
    input.iter().map(field).collect()
}

fn kept(value: &Value) -> Value {
    match value {
        Value::String(text) => hide(text).into(),
        Value::Array(items) => items.iter().map(kept).collect(),
        Value::Object(fields) => kept_fields(fields).into(),
        other => other.clone(),
    }
}

/// The text without each word that can be a secret: an AI can write its ticket in a wrong field, and an error can have it too. Such
/// a word is long and has a digit, so the long name of a function stays.
fn hide(text: &str) -> String {
    let is_end = |letter: char| !(letter.is_ascii_alphanumeric() || "-_".contains(letter));
    let mut kept = String::new();
    // Postgres has no text with this letter.
    for part in text.replace('\0', "").split_inclusive(is_end) {
        let word = part.trim_end_matches(is_end);
        if word.len() >= SECRET && word.contains(|letter: char| letter.is_ascii_digit()) {
            kept += "(hidden)";
            kept += &part[word.len()..];
        } else {
            kept += part;
        }
    }
    kept
}

/// The start of a text that has more than `most` bytes.
fn cut(text: &str, most: usize) -> String {
    if text.len() <= most {
        return text.to_owned();
    }
    format!("{}…", &text[..text.floor_char_boundary(most)])
}

fn filled(text: Option<&String>) -> Option<&str> {
    text.map(|text| text.trim()).filter(|text| !text.is_empty())
}

/// The calls that a person looks at.
pub async fn calls(database: &PgPool, find: &CallFind) -> Result<Calls, Failure> {
    let page = find.page.unwrap_or(1).clamp(1, 1_000_000);
    let endings: &[&str] = match find.show {
        None => &["ok", "empty", "refused", "invalid", "error"],
        Some(Show::Failed) => &["refused", "invalid", "error"],
        Some(Show::Ok) => &["ok"],
        Some(Show::Empty) => &["empty"],
        Some(Show::Refused) => &["refused"],
        Some(Show::Invalid) => &["invalid"],
        Some(Show::Error) => &["error"],
    };
    let rows = sqlx::query_as!(
        Call,
        r#"SELECT id, called_at, tool, ending AS "ending: Ending", repository, model, person, job,
                  EXISTS (SELECT FROM jobs WHERE jobs.id = calls.job) AS "has_job!", input, said
             FROM calls
             WHERE ($1::TEXT IS NULL OR repository = $1) AND ($2::TEXT IS NULL OR tool = $2)
               AND ($3::TEXT IS NULL OR model = $3) AND ending = ANY($4)
             ORDER BY id DESC LIMIT $5 OFFSET $6"#,
        filled(find.repository.as_ref()),
        filled(find.tool.as_ref()),
        filled(find.model.as_ref()),
        endings as &[&str],
        PAGE,
        (page - 1) * PAGE,
    )
    .fetch_all(database)
    .await?;
    let sums = sqlx::query_as!(
        CallSum,
        r#"SELECT repository, model, tool, ending AS "ending: Ending", count(*) AS "count!"
             FROM calls GROUP BY 1, 2, 3, 4 ORDER BY 1, 2, 3, 4"#,
    )
    .fetch_all(database)
    .await?;
    Ok(Calls { now: Utc::now(), sums, rows, page, page_size: PAGE })
}

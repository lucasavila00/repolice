//! The data of the pages with the reports. They only read.

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use ts_rs::TS;

use crate::answer::Failure;

/// The number of reports in one part of the list.
const PAGE: i64 = 50;

/// What the last review says of a report.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, TS, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum Verdict {
    /// No review looked at it.
    Initial,
    /// A checked report: the code breaks the rule.
    Right,
    /// It was never true.
    Wrong,
    /// It was true, and is not now.
    Closed,
}

/// Who gets a wrong result from a checked report. The most important one is first.
#[derive(
    Clone,
    Copy,
    Debug,
    Deserialize,
    Eq,
    JsonSchema,
    Ord,
    PartialEq,
    PartialOrd,
    Serialize,
    TS,
    sqlx::Type,
)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum Level {
    /// A person gets a wrong result today, or a text that does not help them.
    User,
    /// Two places can give different results today, or a text says a thing that is not true.
    Conflict,
    /// Nothing is wrong today. It goes wrong only when somebody changes the code.
    Later,
}

/// The levels, for an AI.
pub const LEVELS: &str = "`user`: a person gets a wrong result today, or a text that does not help them. `conflict`: two places can give different results today, or a text says a thing that is not true. `later`: nothing is wrong today, and it goes wrong only when somebody changes the code.";

/// The query string of the list. An absent or empty one is no filter.
#[derive(Clone, Default, Deserialize, Serialize, TS)]
#[ts(optional_fields = nullable)]
pub struct Find {
    pub repository: Option<String>,
    pub package: Option<String>,
    pub rule: Option<String>,
    /// The first sentence of `Sum`.
    pub sentence: Option<String>,
    /// With none: the open reports, which are right or have no review.
    pub verdict: Option<Verdict>,
    pub text: Option<String>,
    /// The part of the list: the first one is 1.
    pub page: Option<i64>,
}

/// The query string of a page that has only the repository.
#[derive(Clone, Default, Deserialize, Serialize, TS)]
#[ts(optional_fields = nullable)]
pub struct Of {
    pub repository: Option<String>,
}

/// How many reports of one package, one sentence of a rule, one verdict and one level there are.
#[derive(Debug, Serialize, TS)]
pub struct Sum {
    pub repository: String,
    pub package: String,
    pub rule: String,
    /// The first sentence of the place in the rule: the models quote more or less of the text after it.
    pub sentence: String,
    pub verdict: Verdict,
    pub level: Option<Level>,
    #[ts(type = "number")]
    pub count: i64,
}

/// A report in the list.
#[derive(Debug, Serialize, TS)]
pub struct ReportRow {
    #[ts(type = "number")]
    pub id: i64,
    pub repository: String,
    pub package: String,
    pub rule: String,
    pub file: String,
    pub code: String,
    pub fact: String,
    pub verdict: Verdict,
    /// Only of a checked report. With none, it is not known yet: the next review gives it.
    pub level: Option<Level>,
}

/// One part of the list, and the sums of all the reports that have the text of the search.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct List {
    pub sums: Vec<Sum>,
    pub rows: Vec<ReportRow>,
    #[ts(type = "number")]
    pub page: i64,
    #[ts(type = "number")]
    pub page_size: i64,
}

/// A report with all that repolice knows.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    #[serde(flatten)]
    pub row: ReportRow,
    /// The sentence of the rule.
    pub sentence: String,
    /// What the last review says.
    pub why: Option<String>,
    #[ts(type = "string")]
    pub found_at: DateTime<Utc>,
    #[ts(type = "string | null")]
    pub reviewed_at: Option<DateTime<Utc>>,
}

fn filled(text: Option<&String>) -> Option<String> {
    text.map(|text| text.trim().to_owned()).filter(|text| !text.is_empty())
}

/// The sums of the reports that have `text`, of one repository or of all.
pub async fn sums(
    database: &PgPool,
    repository: Option<&String>,
    text: Option<&String>,
) -> Result<Vec<Sum>, Failure> {
    let sums = sqlx::query_as!(
        Sum,
        r#"SELECT repository, package, rule, rtrim(split_part(sentence, '. ', 1), '.') AS "sentence!",
                  state AS "verdict: Verdict", level AS "level: Level", count(*) AS "count!"
             FROM reports
             WHERE ($1::TEXT IS NULL OR repository = $1)
               AND ($2::TEXT IS NULL OR position(lower($2) IN lower(concat_ws(' ', file, code, sentence, fact, why))) > 0)
             GROUP BY 1, 2, 3, 4, 5, 6 ORDER BY 1, 2, 3, 4, 5, 6"#,
        filled(repository),
        filled(text),
    )
    .fetch_all(database)
    .await?;
    Ok(sums)
}

/// The list: each package is together, and the packages with the most checked reports of the first level are first. In a package, the
/// checked reports are first, in the order of their level.
pub async fn list(database: &PgPool, find: &Find) -> Result<List, Failure> {
    let page = find.page.unwrap_or(1).clamp(1, 1_000_000);
    let rows = sqlx::query_as!(
        ReportRow,
        r#"SELECT id, repository, package, rule, file, code, fact, state AS "verdict: Verdict", level AS "level: Level" FROM reports
             WHERE ($1::TEXT IS NULL OR repository = $1)
               AND ($2::TEXT IS NULL OR position(lower($2) IN lower(concat_ws(' ', file, code, sentence, fact, why))) > 0)
               AND ($3::TEXT IS NULL OR package = $3)
               AND ($4::TEXT IS NULL OR rule = $4)
               AND ($5::TEXT IS NULL OR rtrim(split_part(sentence, '. ', 1), '.') = $5)
               AND CASE WHEN $6::TEXT IS NULL THEN state IN ('initial', 'right') ELSE state = $6 END
             WINDOW of_package AS (PARTITION BY repository, package)
             ORDER BY repository, count(*) FILTER (WHERE level = 'user') OVER of_package DESC,
               count(*) FILTER (WHERE level = 'conflict') OVER of_package DESC, count(*) FILTER (WHERE level = 'later') OVER of_package DESC,
               count(*) FILTER (WHERE state = 'right') OVER of_package DESC, package, state <> 'right',
               array_position(ARRAY['user', 'conflict', 'later'], level), rule, file, id
             LIMIT $7 OFFSET $8"#,
        filled(find.repository.as_ref()),
        filled(find.text.as_ref()),
        filled(find.package.as_ref()),
        filled(find.rule.as_ref()),
        filled(find.sentence.as_ref()),
        find.verdict as Option<Verdict>,
        PAGE,
        (page - 1) * PAGE,
    )
    .fetch_all(database)
    .await?;
    let sums = sums(database, find.repository.as_ref(), find.text.as_ref()).await?;
    Ok(List { sums, rows, page, page_size: PAGE })
}

/// One report.
pub async fn finding(database: &PgPool, id: i64) -> Result<Option<Finding>, Failure> {
    let found = sqlx::query!(
        r#"SELECT id, repository, package, rule, file, code, sentence, fact, state AS "verdict: Verdict", level AS "level: Level", why,
                  found_at, reviewed_at FROM reports WHERE id = $1"#,
        id,
    )
    .fetch_optional(database)
    .await?;
    Ok(found.map(|found| Finding {
        row: ReportRow {
            id: found.id,
            repository: found.repository,
            package: found.package,
            rule: found.rule,
            file: found.file,
            code: found.code,
            fact: found.fact,
            verdict: found.verdict,
            level: found.level,
        },
        sentence: found.sentence,
        why: found.why,
        found_at: found.found_at,
        reviewed_at: found.reviewed_at,
    }))
}

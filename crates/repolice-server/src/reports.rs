//! The data of the pages with the reports. They only read.

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use ts_rs::TS;

use crate::answer::Failure;
use crate::checks;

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

/// The level in the query string of the list.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, TS, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum LevelFind {
    User,
    Conflict,
    Later,
    /// A checked report whose level is not known yet.
    Unknown,
}

/// What a report waits for. It comes from the open tasks of the queue, and no table has it.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, TS, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum Waits {
    /// The first review.
    First,
    /// The second review, of another model.
    Second,
    /// The two reviews do not agree, so another model decides.
    Decision,
}

impl Waits {
    /// Its name in a query.
    const fn name(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Second => "second",
            Self::Decision => "decision",
        }
    }
}

/// The query string of the list. An absent or empty one is no filter.
#[derive(Clone, Default, Deserialize, Serialize, TS)]
#[ts(optional_fields = nullable)]
pub struct Find {
    pub repository: Option<String>,
    pub package: Option<String>,
    pub rule: Option<String>,
    /// The first sentence of `Sum`.
    pub sentence: Option<String>,
    /// With none: the open reports, which are right or have no review. With none and `waits`: each verdict, because a wrong or a
    /// closed report can have a review again.
    pub verdict: Option<Verdict>,
    /// Only the checked reports of this level.
    pub level: Option<LevelFind>,
    pub waits: Option<Waits>,
    /// With true: only the reports that can be corrected already. With false: only the others.
    pub outdated: Option<bool>,
    /// Only the archived reports, with each verdict: repolice does not look at their package with their rule now. With none or false,
    /// only the others.
    pub archived: Option<bool>,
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

/// How many reports there are with the same package, sentence of a rule, verdict, level and next step.
#[derive(Debug, Serialize, TS)]
pub struct Sum {
    pub repository: String,
    pub package: String,
    pub rule: String,
    /// The first sentence of the place in the rule: the models quote more or less of the text after it.
    pub sentence: String,
    pub verdict: Verdict,
    pub level: Option<Level>,
    pub waits: Option<Waits>,
    /// If repolice does not look at the package with the rule now.
    pub archived: bool,
    /// If they can be corrected already: they are right, the code or the rule changed after their last review, and no look read it yet.
    pub outdated: bool,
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
    /// With none, it is in no open task.
    pub waits: Option<Waits>,
    /// If it can be corrected already: it is right, the code or the rule changed after its last review, and no look read it yet.
    pub outdated: bool,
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

/// What one review says of a report.
#[derive(Debug, Eq, PartialEq, Serialize, TS)]
pub struct Review {
    pub verdict: Verdict,
    pub level: Option<Level>,
    pub why: String,
    /// The model that did it, when the queue still knows it.
    pub model: Option<String>,
}

/// A report with all that repolice knows.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    #[serde(flatten)]
    pub row: ReportRow,
    /// If repolice does not look at its package with its rule now.
    pub archived: bool,
    /// The sentence of the rule.
    pub sentence: String,
    /// What the last review says.
    pub why: Option<String>,
    /// The two reviews that do not agree, when it waits for a decision. If not, it is empty.
    pub reviews: Vec<Review>,
    #[ts(type = "string")]
    pub found_at: DateTime<Utc>,
    #[ts(type = "string | null")]
    pub reviewed_at: Option<DateTime<Utc>>,
}

fn filled(text: Option<&String>) -> Option<String> {
    text.map(|text| text.trim().to_owned()).filter(|text| !text.is_empty())
}

/// What each report waits for, as two lists for a query: the numbers of the reports, and the names of the steps.
async fn waiting(
    database: &PgPool,
    repository: Option<&String>,
) -> Result<(Vec<i64>, Vec<&'static str>), Failure> {
    let repositories = match filled(repository) {
        Some(one) => vec![one],
        None => checks::repositories(database).await?,
    };
    let mut all = vec![];
    for repository in repositories {
        all.extend(checks::waiting(database, &repository).await?);
    }
    Ok(all.into_iter().map(|(report, waits)| (report, waits.name())).unzip())
}

/// The sums of the reports that have `text`, of one repository or of all. An archived one is only there `with_archived`.
pub async fn sums(
    database: &PgPool,
    repository: Option<&String>,
    text: Option<&String>,
    with_archived: bool,
) -> Result<Vec<Sum>, Failure> {
    let (reports, steps) = waiting(database, repository).await?;
    let sums = sqlx::query_as!(
        Sum,
        r#"SELECT repository, package, rule, rtrim(split_part(sentence, '. ', 1), '.') AS "sentence!",
                  state AS "verdict: Verdict", level AS "level: Level",
                  ($4::TEXT[])[array_position($3::BIGINT[], id)] AS "waits: Waits",
                  NOT EXISTS (
                    SELECT FROM checks
                      WHERE checks.repository = reports.repository AND checks.rule = reports.rule AND checks.package = reports.package) AS "archived!",
                  state = 'right' AND EXISTS (
                    SELECT FROM checks
                      WHERE checks.repository = reports.repository AND checks.rule = reports.rule AND checks.package = reports.package
                        AND suspected_by IS NULL AND changed_at > reviewed_at) AS "outdated!", count(*) AS "count!"
             FROM reports
             WHERE ($1::TEXT IS NULL OR repository = $1)
               AND ($5 OR EXISTS (
                    SELECT FROM checks
                      WHERE checks.repository = reports.repository AND checks.rule = reports.rule AND checks.package = reports.package))
               AND ($2::TEXT IS NULL OR position(lower($2) IN lower(concat_ws(' ', file, code, sentence, fact, why))) > 0)
             GROUP BY 1, 2, 3, 4, 5, 6, 7, 8, 9 ORDER BY 1, 2, 3, 4, 5, 6, 7, 8, 9"#,
        filled(repository),
        filled(text),
        &reports,
        &steps as &[&str],
        with_archived,
    )
    .fetch_all(database)
    .await?;
    Ok(sums)
}

/// The list: each package is together, and the packages with the most checked reports of the first level are first. In a package, the
/// checked reports are first, in the order of their level.
pub async fn list(database: &PgPool, find: &Find) -> Result<List, Failure> {
    let page = find.page.unwrap_or(1).clamp(1, 1_000_000);
    let (reports, steps) = waiting(database, find.repository.as_ref()).await?;
    let rows = sqlx::query_as!(
        ReportRow,
        r#"SELECT id, repository, package, rule, file, code, fact, state AS "verdict: Verdict", level AS "level: Level",
                  ($12::TEXT[])[array_position($11::BIGINT[], id)] AS "waits: Waits",
                  state = 'right' AND EXISTS (
                    SELECT FROM checks
                      WHERE checks.repository = reports.repository AND checks.rule = reports.rule AND checks.package = reports.package
                        AND suspected_by IS NULL AND changed_at > reviewed_at) AS "outdated!" FROM reports
             WHERE ($1::TEXT IS NULL OR repository = $1)
               AND EXISTS (
                    SELECT FROM checks
                      WHERE checks.repository = reports.repository AND checks.rule = reports.rule AND checks.package = reports.package) <> $13
               AND ($2::TEXT IS NULL OR position(lower($2) IN lower(concat_ws(' ', file, code, sentence, fact, why))) > 0)
               AND ($3::TEXT IS NULL OR package = $3)
               AND ($4::TEXT IS NULL OR rule = $4)
               AND ($5::TEXT IS NULL OR rtrim(split_part(sentence, '. ', 1), '.') = $5)
               AND CASE WHEN $6::TEXT IS NOT NULL THEN state = $6 ELSE $13 OR $10::TEXT IS NOT NULL OR state IN ('initial', 'right') END
               AND ($9::TEXT IS NULL OR (state = 'right' AND COALESCE(level, 'unknown') = $9))
               AND ($14::BOOLEAN IS NULL OR (state = 'right' AND EXISTS (
                       SELECT FROM checks
                         WHERE checks.repository = reports.repository AND checks.rule = reports.rule AND checks.package = reports.package
                           AND suspected_by IS NULL AND changed_at > reviewed_at)) = $14)
               AND ($10::TEXT IS NULL OR ($12::TEXT[])[array_position($11::BIGINT[], id)] = $10)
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
        find.level as Option<LevelFind>,
        find.waits as Option<Waits>,
        &reports,
        &steps as &[&str],
        find.archived.unwrap_or_default(),
        find.outdated,
    )
    .fetch_all(database)
    .await?;
    let sums = sums(database, find.repository.as_ref(), find.text.as_ref(), true).await?;
    Ok(List { sums, rows, page, page_size: PAGE })
}

/// One report.
pub async fn finding(database: &PgPool, id: i64) -> Result<Option<Finding>, Failure> {
    let found = sqlx::query!(
        r#"SELECT id, repository, package, rule, file, code, sentence, fact, state AS "verdict: Verdict", level AS "level: Level", why,
                  found_at, reviewed_at,
                  NOT EXISTS (
                    SELECT FROM checks
                      WHERE checks.repository = reports.repository AND checks.rule = reports.rule AND checks.package = reports.package) AS "archived!",
                  state = 'right' AND EXISTS (
                    SELECT FROM checks
                      WHERE checks.repository = reports.repository AND checks.rule = reports.rule AND checks.package = reports.package
                        AND suspected_by IS NULL AND changed_at > reviewed_at) AS "outdated!" FROM reports WHERE id = $1"#,
        id,
    )
    .fetch_optional(database)
    .await?;
    let Some(found) = found else { return Ok(None) };
    let waiting = checks::waiting(database, &found.repository).await?;
    let waits = waiting.into_iter().find(|(report, _)| *report == id).map(|(_, waits)| waits);
    let reviews = if waits == Some(Waits::Decision) {
        checks::two_reviews(database, &found.repository, id).await?
    } else {
        vec![]
    };
    Ok(Some(Finding {
        archived: found.archived,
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
            waits,
            outdated: found.outdated,
        },
        sentence: found.sentence,
        why: found.why,
        reviews,
        found_at: found.found_at,
        reviewed_at: found.reviewed_at,
    }))
}

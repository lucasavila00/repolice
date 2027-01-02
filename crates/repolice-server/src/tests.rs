//! Stories of the tasks, each in a new database.

use std::slice::from_ref;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use repolice_core::{Batching, Check, Checks, Push};
use serde_json::{Map, Value, json};
use sqlx::PgPool;
use tower::ServiceExt as _;

use crate::activity::{Call, CallFind, Ending, Show, calls, last_push};
use crate::checks::{
    self, Answer, Because, Found, Kind, Left, Outcome, Place, Step, Taken, checked, done, fail,
    left, release, repositories, take,
};
use crate::config::{Config, Origin};
use crate::mcp::{Said, Tools, no_task, told};
use crate::models::{Models, list, model_name, reviewers};
use crate::push::{self, Key};
use crate::reports::{self, Find, LEVELS, Level, LevelFind, Review, Verdict, Waits};
use crate::sealed::{Use, seal_value};
use crate::server::{Server, router};
use crate::sign_in::Person;
use crate::web_app::WebApp;

const SHOP: &str = "acme/shop";
const ANA: &str = "ana@example.com";
/// Three models. The first one did all the looks before the table `checks`. The lists permit the second one only to decide, and the
/// third one only to give hints.
const ONE: &str = "deepseek-v4.1-flash-1214";
const TWO: &str = "glm-5.4";
const THREE: &str = "glm-5";
/// The other model for reviews.
const FOUR: &str = "glm-5.3-flash";

/// The tables of the queue. The macro makes those of this crate.
async fn tables(database: &PgPool) {
    job_queue::migrate(database).await.unwrap();
}

fn check(rule: &str, package: &str, hash: &str) -> Check {
    Check {
        rule: rule.to_owned(),
        package: package.to_owned(),
        rule_hash: format!("{rule}-{hash}"),
        package_hash: format!("{package}-1"),
    }
}

/// The answer of a look. A change touches no report.
fn found(places: Vec<Place>) -> Answer {
    touching(places, Some(vec![]))
}

fn touching(places: Vec<Place>, touched: Option<Vec<i64>>) -> Answer {
    let (summary, opinion) = ("A list library.".to_owned(), "`first` is the weakest.".to_owned());
    Answer::Found(Found { summary, opinion, places, touched })
}

fn place(file: &str) -> Place {
    Place {
        file: file.to_owned(),
        code: "list[0]".to_owned(),
        rule: "A function never panics.".to_owned(),
        fact: "An empty list panics.".to_owned(),
    }
}

fn right() -> Outcome {
    right_at(Level::Later)
}

fn right_at(level: Level) -> Outcome {
    Outcome::Right("`render` calls it with an empty list.".to_owned(), Some(level))
}

fn wrong() -> Outcome {
    Outcome::Wrong("The list has an item.".to_owned())
}

fn files(task: &Taken) -> Vec<&str> {
    task.reports.iter().map(|report| &*report.file).collect()
}

/// A push that wants a full look when a package did not change for these hours.
async fn push_after(
    full_after_hours: u16,
    database: &PgPool,
    repository: &str,
    commit: &str,
    checks: &[Check],
) -> Result<u64, crate::answer::Failure> {
    let checks = Checks { commit: commit.to_owned(), checks: checks.to_vec() };
    // With no tests in a package, its two hashes change together.
    let product_hashes = checks
        .checks
        .iter()
        .map(|check| (check.package.clone(), check.package_hash.clone()))
        .collect();
    let sent = Push {
        full_after_hours,
        skip_test_changes: true,
        product_hashes,
        batching: Batching::default(),
        checks,
    };
    checks::push(database, repository, &sent).await
}

async fn push(
    database: &PgPool,
    repository: &str,
    commit: &str,
    checks: &[Check],
) -> Result<u64, crate::answer::Failure> {
    push_after(3, database, repository, commit, checks).await
}

fn models() -> Models {
    let list = |models: &[&str]| list("X_MODELS", &models.join(", ")).unwrap();
    Models {
        hint: list(&[THREE]),
        suspect: list(&[ONE]),
        review: list(&[ONE, FOUR]),
        decide: list(&[TWO]),
    }
}

fn config() -> Config {
    Config {
        web_app: "unused".into(),
        app_url: Origin::read("https://app.test").unwrap(),
        oidc_issuer_url: "https://issuer.test".to_owned(),
        oidc_client_id: "repolice".to_owned(),
        client_secret: "secret".to_owned(),
        token_signing_secret: "a secret of 32 characters or more".to_owned(),
        models: models(),
    }
}

/// A web app with no files: a page is only its JSON.
fn web_app() -> WebApp {
    let mut web_app = WebApp::default();
    "<!--page-->".clone_into(&mut web_app.document);
    web_app
}

async fn next(database: &PgPool, kind: Option<Kind>) -> Option<Taken> {
    let kinds = kind.map_or(vec![Kind::Suspect, Kind::Review, Kind::Decide], |kind| vec![kind]);
    take(database, SHOP, &kinds, ONE, ANA).await.unwrap().into_iter().next()
}

/// All the reviews that one `take` gives.
async fn reviews(database: &PgPool) -> Vec<Taken> {
    take(database, SHOP, &[Kind::Review], ONE, ANA).await.unwrap()
}

/// The next review of the other model.
async fn second(database: &PgPool) -> Option<Taken> {
    take(database, SHOP, &[Kind::Review], FOUR, ANA).await.unwrap().into_iter().next()
}

/// The next suspect task of a model.
async fn look(database: &PgPool, model: &str) -> Option<Taken> {
    take(database, SHOP, &[Kind::Suspect], model, ANA).await.unwrap().into_iter().next()
}

/// The next hint task of a model.
async fn hint(database: &PgPool, model: &str) -> Option<Taken> {
    take(database, SHOP, &[Kind::Hint], model, ANA).await.unwrap().into_iter().next()
}

/// The look that a check needs: it finds these places.
async fn looked(database: &PgPool, places: Vec<Place>) {
    let task = look(database, ONE).await.unwrap();
    assert_eq!(answer(database, &task, found(places)).await.unwrap(), "Saved.");
}

/// The look at a change that touches the open reports in these files.
async fn looked_at_change(database: &PgPool, places: Vec<Place>, touched: &[&str]) {
    let task = look(database, ONE).await.unwrap();
    assert!(task.task.base.is_some());
    let touched = numbers(&task, touched);
    assert_eq!(answer(database, &task, touching(places, Some(touched))).await.unwrap(), "Saved.");
}

/// The numbers of the reports in these files.
fn numbers(task: &Taken, files: &[&str]) -> Vec<i64> {
    let reports = task.reports.iter().filter(|report| files.contains(&&*report.file));
    reports.map(|report| report.id).collect()
}

/// The check of a package whose code is this one.
fn code(package_hash: &str) -> [Check; 1] {
    let package_hash = package_hash.to_owned();
    [Check { package_hash, ..check("no-panic", "crates/list", "1") }]
}

/// The files of the checked reports.
async fn right_files(database: &PgPool) -> Vec<String> {
    let reports = checked(database, SHOP, None).await.unwrap().0;
    reports.into_iter().map(|report| report.file).collect()
}

/// The number of checks that need a suspect look.
async fn need(database: &PgPool) -> usize {
    let mut count = 0;
    for name in repositories(database).await.unwrap() {
        let all = checks::all(database, &name).await.unwrap();
        count += all.iter().filter(|check| check.look != Step::Done).count();
    }
    count
}

async fn answer(database: &PgPool, task: &Taken, answer: Answer) -> Result<&'static str, String> {
    done(database, &task.ticket, &answer).await.unwrap().map(|ended| ended.said)
}

#[sqlx::test]
async fn the_end_of_a_task_says_what_is_left(database: PgPool) {
    tables(&database).await;
    let checks = [check("no-panic", "crates/list", "1"), check("no-panic", "crates/map", "1")];
    push(&database, SHOP, "c1", &checks).await.unwrap();
    let first = next(&database, Some(Kind::Suspect)).await.unwrap();
    let ended = done(&database, &first.ticket, &found(vec![])).await.unwrap().unwrap();
    assert_eq!(
        ended.line,
        "Done: found 0 places in crates/list (rule no-panic). 1 more suspect task is ready for you."
    );
    // The review of this place is no suspect task.
    let second = next(&database, Some(Kind::Suspect)).await.unwrap();
    let places = found(vec![place("a.rs")]);
    let ended = done(&database, &second.ticket, &places).await.unwrap().unwrap();
    assert_eq!(
        ended.line,
        "Done: found 1 place in crates/map (rule no-panic). No other suspect task is ready for you now."
    );
    // The second review of it is for another model.
    let review = next(&database, Some(Kind::Review)).await.unwrap();
    let outcomes = Answer::Outcomes(vec![right()]);
    let ended = done(&database, &review.ticket, &outcomes).await.unwrap().unwrap();
    assert_eq!(
        ended.line,
        "Done: reviewed 1 report in crates/map (rule no-panic). No other review task is ready for you now."
    );
}

#[sqlx::test]
async fn a_place_becomes_a_checked_report(database: PgPool) {
    tables(&database).await;
    let checks = [check("no-panic", "crates/list", "1"), check("no-panic", "crates/text", "1")];
    assert_eq!(push(&database, SHOP, "c1", &checks).await.unwrap(), 2);
    // The same checks at another commit need no new look.
    assert_eq!(push(&database, SHOP, "c2", &checks).await.unwrap(), 0);
    assert!(take(&database, "acme/other", &[Kind::Suspect], ONE, ANA).await.unwrap().is_empty());

    let (list, text) = (next(&database, None).await.unwrap(), next(&database, None).await.unwrap());
    assert_eq!(
        (&*list.task.check.package, &*text.task.check.package, &*list.task.commit),
        ("crates/list", "crates/text", "c2")
    );
    assert!(next(&database, None).await.is_none());

    // A wrong form saves nothing.
    let wrong_kind = answer(&database, &list, Answer::Outcomes(vec![])).await;
    assert_eq!(wrong_kind.unwrap_err(), "A suspect or a hint task needs `found`.");
    let empty = found(vec![Place { fact: " ".to_owned(), ..place("a.rs") }]);
    assert_eq!(
        answer(&database, &list, empty).await.unwrap_err(),
        "A text of the answer is empty."
    );

    let Answer::Found(no_opinion) = found(vec![]) else { unreachable!() };
    let no_opinion = Answer::Found(Found { opinion: " ".to_owned(), ..no_opinion });
    assert!(answer(&database, &list, no_opinion).await.is_err());

    let places = vec![place("a.rs"), place("b.rs")];
    answer(&database, &text, found(vec![])).await.unwrap();
    answer(&database, &list, found(places)).await.unwrap();
    let again = answer(&database, &list, found(vec![])).await.unwrap_err();
    assert!(again.starts_with("No open task has this ticket"), "{again}");

    assert!(next(&database, Some(Kind::Suspect)).await.is_none());
    let review = next(&database, None).await.unwrap();
    assert_eq!((review.kind, &*review.task.check.package), (Kind::Review, "crates/list"));
    assert_eq!(files(&review), ["a.rs", "b.rs"]);
    assert_eq!(checked(&database, SHOP, None).await.unwrap().1, 2);
    let one = Answer::Outcomes(vec![right()]);
    let refused = answer(&database, &review, one).await.unwrap_err();
    assert_eq!(refused, "The task has 2 reports, and you sent 1 outcomes.");
    let no_reason = Answer::Outcomes(vec![right(), Outcome::Wrong(" ".to_owned())]);
    let refused = answer(&database, &review, no_reason).await.unwrap_err();
    assert_eq!(refused, "A text of the answer is empty.");
    agree(&database, &review, vec![right(), wrong()]).await;

    assert!(next(&database, None).await.is_none());
    let (reports, waiting) = checked(&database, SHOP, Some("crates/list")).await.unwrap();
    assert_eq!((reports.len(), &*reports[0].file, waiting), (1, "a.rs", 0));
    assert!(checked(&database, SHOP, Some("crates/text")).await.unwrap().0.is_empty());
    assert!(checked(&database, "acme/other", None).await.unwrap().0.is_empty());

    // The pages: the open ones, a verdict, a search and a sentence.
    let seen = async |find: Find| {
        let list = reports::list(&database, &find).await.unwrap();
        list.rows.into_iter().map(|row| row.file).collect::<Vec<_>>()
    };
    let some = |text: &str| Some(text.to_owned());
    assert_eq!(seen(Find::default()).await, ["a.rs"]);
    let wrong = Find { verdict: Some(Verdict::Wrong), ..Find::default() };
    assert_eq!(seen(Find { text: some("HAS an item"), ..wrong.clone() }).await, ["b.rs"]);
    assert!(seen(Find { text: some("50%"), ..wrong.clone() }).await.is_empty());
    let sums = reports::sums(&database, None, None, false).await.unwrap();
    assert_eq!(sums.iter().map(|sum| sum.count).collect::<Vec<_>>(), [1, 1]);
    assert_eq!(sums[0].sentence, "A function never panics");
    let sentence = some(&sums[0].sentence);
    assert_eq!(seen(Find { sentence, page: Some(1), ..wrong }).await, ["b.rs"]);
}

/// Two reviews that say the same.
async fn agree(database: &PgPool, first: &Taken, outcomes: Vec<Outcome>) {
    answer(database, first, Answer::Outcomes(outcomes.clone())).await.unwrap();
    let second = second(database).await.unwrap();
    assert_eq!(files(&second), files(first));
    answer(database, &second, Answer::Outcomes(outcomes)).await.unwrap();
}

#[sqlx::test]
async fn a_strong_model_decides_only_what_two_reviews_do_not_agree_on(database: PgPool) {
    tables(&database).await;
    push(&database, SHOP, "c", &[check("no-panic", "crates/list", "1")]).await.unwrap();
    looked(&database, vec![place("a.rs"), place("b.rs"), place("c.rs")]).await;

    let first = next(&database, None).await.unwrap();
    let outcomes = Answer::Outcomes(vec![right(), right(), wrong()]);
    answer(&database, &first, outcomes).await.unwrap();
    // One review is not enough.
    assert_eq!(checked(&database, SHOP, None).await.unwrap().1, 3);
    let second = second(&database).await.unwrap();
    assert_eq!((second.kind, files(&second)), (Kind::Review, vec!["a.rs", "b.rs", "c.rs"]));
    let outcomes = Answer::Outcomes(vec![right(), wrong(), wrong()]);
    answer(&database, &second, outcomes).await.unwrap();

    let (open, waiting) = checked(&database, SHOP, None).await.unwrap();
    assert_eq!((open.len(), &*open[0].file, waiting), (1, "a.rs", 1));
    assert!(next(&database, Some(Kind::Review)).await.is_none());
    let decide = next(&database, None).await.unwrap();
    assert_eq!((decide.kind, files(&decide)), (Kind::Decide, vec!["b.rs"]));
    assert!(matches!(
        decide.task.before.iter().map(Vec::as_slice).collect::<Vec<_>>()[..],
        [[Outcome::Right(..)], [Outcome::Wrong(_)]]
    ));
    answer(&database, &decide, Answer::Outcomes(vec![right()])).await.unwrap();
    let (open, waiting) = checked(&database, SHOP, None).await.unwrap();
    assert_eq!((open.len(), waiting), (2, 0));
    assert!(next(&database, None).await.is_none());
}

#[sqlx::test]
async fn the_pages_say_what_a_report_waits_for(database: PgPool) {
    tables(&database).await;
    push(&database, SHOP, "c1", &code("p1")).await.unwrap();
    looked(&database, vec![place("a.rs"), place("b.rs"), place("c.rs")]).await;
    let seen = async |find: Find| {
        let list = reports::list(&database, &find).await.unwrap();
        list.rows.into_iter().map(|row| (row.file, row.waits)).collect::<Vec<_>>()
    };
    let of = |waits| Find { waits: Some(waits), ..Find::default() };
    let all = |waits| ["a.rs", "b.rs", "c.rs"].map(|file| (file.to_owned(), Some(waits)));
    let a = ("a.rs".to_owned(), Some(Waits::Decision));
    let b = ("b.rs".to_owned(), Some(Waits::Decision));

    assert_eq!(seen(of(Waits::First)).await, all(Waits::First));
    // An AI that has the task changes nothing.
    let first = next(&database, None).await.unwrap();
    assert_eq!(seen(Find::default()).await, all(Waits::First));
    answer(&database, &first, Answer::Outcomes(vec![right(), right(), wrong()])).await.unwrap();
    assert!(seen(of(Waits::First)).await.is_empty());
    assert_eq!(seen(of(Waits::Second)).await, all(Waits::Second));
    let review = second(&database).await.unwrap();
    answer(&database, &review, Answer::Outcomes(vec![right(), wrong(), wrong()])).await.unwrap();

    assert!(seen(of(Waits::Second)).await.is_empty());
    assert_eq!(seen(of(Waits::Decision)).await, from_ref(&b));
    let sums = reports::sums(&database, None, None, false).await.unwrap();
    let waits: Vec<_> = sums.iter().map(|sum| (sum.verdict, sum.waits, sum.count)).collect();
    assert_eq!(waits.len(), 3);
    assert!(waits.contains(&(Verdict::Initial, Some(Waits::Decision), 1)), "{waits:?}");
    let ids = reports::list(&database, &of(Waits::Decision)).await.unwrap().rows;
    let report = async |id| reports::finding(&database, id).await.unwrap().unwrap();
    let says = |outcome: &Outcome, model: &str| {
        let (verdict, why, level) = match outcome.clone() {
            Outcome::Right(why, level) => (Verdict::Right, why, level),
            Outcome::Wrong(why) => (Verdict::Wrong, why, None),
            Outcome::Closed(why) => (Verdict::Closed, why, None),
        };
        Review { verdict, level, why, model: Some(model.to_owned()) }
    };
    let found = report(ids[0].id).await;
    assert_eq!(found.reviews, [says(&right(), ONE), says(&wrong(), FOUR)]);
    let decide = next(&database, None).await.unwrap();
    answer(&database, &decide, Answer::Outcomes(vec![right()])).await.unwrap();
    assert!(seen(of(Waits::Decision)).await.is_empty());
    assert!(report(ids[0].id).await.reviews.is_empty());

    // A checked report that the reviews look at again keeps its verdict until the decision.
    push(&database, SHOP, "c2", &code("p2")).await.unwrap();
    looked_at_change(&database, vec![], &["a.rs"]).await;
    let first = next(&database, None).await.unwrap();
    answer(&database, &first, Answer::Outcomes(vec![right()])).await.unwrap();
    let review = second(&database).await.unwrap();
    let closed = Outcome::Closed("It has a check now.".to_owned());
    answer(&database, &review, Answer::Outcomes(vec![closed.clone()])).await.unwrap();
    assert_eq!(seen(of(Waits::Decision)).await, from_ref(&a));
    let checked = Find { verdict: Some(Verdict::Right), ..of(Waits::Decision) };
    assert_eq!(seen(checked).await, from_ref(&a));
    let rows = reports::list(&database, &of(Waits::Decision)).await.unwrap().rows;
    assert_eq!(report(rows[0].id).await.reviews, [says(&right(), ONE), says(&closed, FOUR)]);

    // The filter of the level: only a checked report has one, or has one that is not known.
    sqlx::query("UPDATE reports SET level = NULL WHERE file = 'b.rs'")
        .execute(&database)
        .await
        .unwrap();
    let of = |level| Find { level: Some(level), ..Find::default() };
    assert_eq!(seen(of(LevelFind::Later)).await, [a]);
    assert_eq!(seen(of(LevelFind::Unknown)).await, [("b.rs".to_owned(), None)]);
    assert!(seen(of(LevelFind::User)).await.is_empty());
}

#[sqlx::test]
async fn the_reports_where_a_person_gets_a_wrong_result_are_first(database: PgPool) {
    tables(&database).await;
    let checks = ["cart", "list"].map(|package| check("no-panic", package, "1"));
    push(&database, SHOP, "c1", &checks).await.unwrap();
    let right = |why: &str, level| Outcome::Right(why.to_owned(), Some(level));
    looked(&database, vec![place("z.rs")]).await;
    let cart = next(&database, Some(Kind::Review)).await.unwrap();
    assert_eq!(cart.task.check.package, "cart");
    agree(&database, &cart, vec![right("w", Level::Conflict)]).await;

    looked(&database, ["a.rs", "b.rs", "c.rs", "d.rs"].map(place).to_vec()).await;
    let first = next(&database, Some(Kind::Review)).await.unwrap();
    let one = vec![
        right("one", Level::Later),
        right("one", Level::User),
        right("one", Level::Conflict),
        right("one", Level::User),
    ];
    answer(&database, &first, Answer::Outcomes(one)).await.unwrap();
    let two = vec![
        right("two", Level::Conflict),
        right("two", Level::Later),
        right("two", Level::Conflict),
        wrong(),
    ];
    let second = second(&database).await.unwrap();
    answer(&database, &second, Answer::Outcomes(two)).await.unwrap();

    // Another level is no disagreement: the higher one counts, with its reason.
    let decide = next(&database, None).await.unwrap();
    assert_eq!((decide.kind, files(&decide)), (Kind::Decide, vec!["d.rs"]));
    let seen = async || {
        let list = reports::list(&database, &Find::default()).await.unwrap();
        list.rows.into_iter().map(|row| (row.file, row.level)).collect::<Vec<_>>()
    };
    let row = |file: &str, level| (file.to_owned(), level);
    let (user, conflict) = (Some(Level::User), Some(Level::Conflict));
    // The package with the most of the first level is first.
    assert_eq!(
        seen().await,
        [
            row("b.rs", user),
            row("a.rs", conflict),
            row("c.rs", conflict),
            row("d.rs", None),
            row("z.rs", conflict)
        ]
    );
    let (open, _) = checked(&database, SHOP, Some("list")).await.unwrap();
    let whys: Vec<_> = open.iter().map(|report| report.why.as_deref().unwrap()).collect();
    assert_eq!(whys, ["one", "two", "two"]);

    // The strong model gives the level itself.
    let outcomes = Answer::Outcomes(vec![right("three", Level::Later)]);
    answer(&database, &decide, outcomes).await.unwrap();
    assert_eq!(seen().await[3], row("d.rs", Some(Level::Later)));

    // A report whose level is not known is the last checked one. A closed report has no level.
    sqlx::query("UPDATE reports SET level = NULL WHERE file = 'b.rs'")
        .execute(&database)
        .await
        .unwrap();
    let order: Vec<_> = seen().await.into_iter().map(|(file, _)| file).collect();
    assert_eq!(order, ["a.rs", "c.rs", "d.rs", "b.rs", "z.rs"]);
    push(&database, SHOP, "c2", &checks[..1]).await.unwrap();
    assert_eq!(seen().await, [row("z.rs", conflict)]);
}

#[sqlx::test]
async fn a_right_outcome_needs_a_level(database: PgPool) {
    tables(&database).await;
    push(&database, SHOP, "c1", &[check("no-panic", "crates/list", "1")]).await.unwrap();
    looked(&database, vec![place("a.rs"), place("b.rs")]).await;
    let read = |outcomes: Value| {
        serde_json::from_value::<Answer>(json!({ "outcomes": outcomes }))
            .map_err(|error| error.to_string())
    };
    let first = next(&database, None).await.unwrap();
    // The form of before the levels.
    let old = read(json!([{ "wrong": "x" }, { "right": "y" }])).unwrap();
    let refused = answer(&database, &first, old).await.unwrap_err();
    assert!(refused.starts_with("The outcome 2 is `right` and has no `level`."), "{refused}");
    assert!(refused.contains("`conflict`: two places"), "{refused}");
    for (outcome, says) in [
        (json!({ "right": "x", "level": "high" }), "expected one of `user`, `conflict`, `later`"),
        (json!({ "wrong": "x", "level": "later" }), "only `right` has a `level`"),
        (
            json!({ "right": "x", "closed": "y", "level": "later" }),
            "one of `right`, `wrong` and `closed`",
        ),
        (json!({}), "one of `right`, `wrong` and `closed`"),
    ] {
        let error = read(json!([outcome])).unwrap_err();
        assert!(error.contains(says), "{error}");
    }
    let new = json!([{ "right": "x", "level": "user" }, { "right": "y", "level": "later" }]);
    let Answer::Outcomes(new) = read(new).unwrap() else { unreachable!() };
    assert_eq!(
        new,
        [
            Outcome::Right("x".to_owned(), Some(Level::User)),
            Outcome::Right("y".to_owned(), Some(Level::Later))
        ]
    );
    answer(&database, &first, Answer::Outcomes(new)).await.unwrap();

    // A first review that the queue has from before the levels.
    let old = "UPDATE jobs SET data = jsonb_set(data, '{before}', '[[{\"right\": \"x\"}, {\"right\": \"y\"}]]') WHERE finished_at IS NULL";
    sqlx::query(old).execute(&database).await.unwrap();
    let second = second(&database).await.unwrap();
    assert_eq!(second.task.before[0][0], Outcome::Right("x".to_owned(), None));
    let outcomes = vec![right_at(Level::Conflict), wrong()];
    answer(&database, &second, Answer::Outcomes(outcomes)).await.unwrap();
    let (open, _) = checked(&database, SHOP, None).await.unwrap();
    assert_eq!((open.len(), open[0].level), (1, Some(Level::Conflict)));
    // The two reviews of the other report are in the `decide` task.
    let decide = next(&database, None).await.unwrap();
    assert_eq!((decide.kind, files(&decide)), (Kind::Decide, vec!["b.rs"]));
    told(SHOP, from_ref(&decide)).unwrap();
}

#[sqlx::test]
async fn two_different_models_do_the_two_reviews(database: PgPool) {
    tables(&database).await;
    push(&database, SHOP, "c1", &[check("no-panic", "crates/list", "1")]).await.unwrap();
    looked(&database, vec![place("a.rs")]).await;
    // Only an answer counts: the first model gave the review back.
    let back = second(&database).await.unwrap();
    fail(&database, &back.ticket, "no access").await.unwrap().unwrap();
    let first = next(&database, Some(Kind::Review)).await.unwrap();
    answer(&database, &first, Answer::Outcomes(vec![right()])).await.unwrap();

    let same = model_name("openrouter/deepseek/deepseek-v4.1-flash-1214:floor");
    let kinds = [Kind::Suspect, Kind::Review];
    assert!(take(&database, SHOP, &kinds, &same, ANA).await.unwrap().is_empty());
    let db = &mut *database.acquire().await.unwrap();
    let text = no_task(&[Kind::Review], ONE, &left(db, SHOP, ONE).await.unwrap());
    assert!(
        text.ends_with(
            "NO review TASK. 1 reviews wait for another model, because deepseek-v4.1-flash-1214 did the first review of them."
        ),
        "{text}"
    );
    let other = left(db, SHOP, FOUR).await.unwrap();
    assert_eq!((other.reviews, other.second_reviews), (1, 0));

    // A failure of the second review changes nothing. Its text says nothing of the first one.
    let task = second(&database).await.unwrap();
    let text = told(SHOP, from_ref(&task)).unwrap();
    assert!(!text.contains(ONE) && !text.contains("calls it with an empty list"), "{text}");
    fail(&database, &task.ticket, "no access").await.unwrap().unwrap();
    assert!(next(&database, Some(Kind::Review)).await.is_none());

    // A push and a suspect look do not stop it. It is about the new code now, and it ends the report.
    push(&database, SHOP, "c2", &[check("no-panic", "crates/list", "2")]).await.unwrap();
    looked(&database, vec![]).await;
    assert!(next(&database, Some(Kind::Review)).await.is_none());
    let task = second(&database).await.unwrap();
    assert_eq!((&*task.task.commit, &*task.task.check.rule_hash), ("c2", "no-panic-2"));
    assert!(told(SHOP, from_ref(&task)).unwrap().contains("c2"));
    answer(&database, &task, Answer::Outcomes(vec![right()])).await.unwrap();
    assert_eq!(checked(&database, SHOP, None).await.unwrap().0.len(), 1);
    let hash: String =
        sqlx::query_scalar("SELECT rule_hash FROM reports").fetch_one(&database).await.unwrap();
    assert_eq!(hash, "no-panic-2");
    assert!(next(&database, None).await.is_none());
}

#[sqlx::test]
async fn two_reviews_of_different_code_that_do_not_agree_have_a_decide_task(database: PgPool) {
    tables(&database).await;
    let list = |hash| [check("no-panic", "crates/list", hash)];
    push(&database, SHOP, "c1", &list("1")).await.unwrap();
    looked(&database, vec![place("a.rs")]).await;
    let first = next(&database, None).await.unwrap();
    // The push comes while the first review runs. It keeps its commit, and its answer counts.
    push(&database, SHOP, "c2", &list("2")).await.unwrap();
    looked(&database, vec![place("a.rs")]).await;
    assert_eq!(first.task.commit, "c1");
    let said = answer(&database, &first, Answer::Outcomes(vec![right()])).await.unwrap();
    assert_eq!(said, "Saved.");
    let second = second(&database).await.unwrap();
    assert_eq!(second.task.commit, "c2");
    let closed = Outcome::Closed("It has a check now.".to_owned());
    answer(&database, &second, Answer::Outcomes(vec![closed.clone()])).await.unwrap();

    push(&database, SHOP, "c3", &list("3")).await.unwrap();
    looked(&database, vec![]).await;
    let decide = next(&database, None).await.unwrap();
    assert_eq!((decide.kind, &*decide.task.commit), (Kind::Decide, "c3"));
    assert_eq!(decide.task.check, list("3")[0]);
    assert_eq!(decide.task.before, [[right()], [closed.clone()]]);
    answer(&database, &decide, Answer::Outcomes(vec![closed])).await.unwrap();
    let (open, waiting) = checked(&database, SHOP, None).await.unwrap();
    assert_eq!((open.len(), waiting), (0, 0));
    assert!(next(&database, None).await.is_none());
}

#[test]
fn one_model_is_not_enough_for_the_reviews() {
    assert_eq!(reviewers("a, b").unwrap(), ["a", "b"]);
    for text in ["a", "a, a"] {
        let error = reviewers(text).unwrap_err().to_string();
        assert!(error.starts_with("REVIEW_MODELS has only one model"), "{error}");
    }
}

#[sqlx::test]
async fn only_a_new_review_closes_a_report(database: PgPool) {
    tables(&database).await;
    // White space does not count.
    let place = |file: &str, space: &str| Place { code: format!("list{space}[0]"), ..place(file) };
    push(&database, SHOP, "c1", &code("p1")).await.unwrap();
    looked(&database, vec![place("a.rs", ""), place("b.rs", "")]).await;
    let review = next(&database, None).await.unwrap();
    agree(&database, &review, vec![right(), wrong()]).await;

    // The wrong one does not come back: the rule is the same. The change touches the right one.
    push(&database, SHOP, "c2", &code("p2")).await.unwrap();
    looked_at_change(&database, vec![place("b.rs", " "), place("c.rs", "")], &["a.rs"]).await;
    let review = next(&database, None).await.unwrap();
    assert_eq!(files(&review), ["a.rs", "c.rs"]);
    assert_eq!((&*review.reports[0].state, &*review.reports[1].state), ("right", "initial"));
    assert_eq!(right_files(&database).await, ["a.rs"]);
    let closed = Outcome::Closed("It has a check now.".to_owned());
    agree(&database, &review, vec![closed, right()]).await;
    assert_eq!(right_files(&database).await, ["c.rs"]);

    // The correction went away. The change does not touch the other report.
    push(&database, SHOP, "c3", &code("p3")).await.unwrap();
    looked_at_change(&database, vec![place("a.rs", "  ")], &[]).await;
    let review = next(&database, None).await.unwrap();
    assert_eq!(files(&review), ["a.rs"]);
    agree(&database, &review, vec![right()]).await;
    assert_eq!(right_files(&database).await, ["a.rs", "c.rs"]);
}

#[sqlx::test]
async fn a_full_look_gives_a_review_to_the_right_reports_that_it_did_not_find(database: PgPool) {
    tables(&database).await;
    push(&database, SHOP, "c1", &[check("no-panic", "crates/list", "1")]).await.unwrap();
    looked(&database, vec![place("a.rs"), place("b.rs")]).await;
    agree(&database, &next(&database, None).await.unwrap(), vec![right(), right()]).await;

    // A new text of the rule makes a look at the full package. A hint moves nothing.
    push(&database, SHOP, "c2", &[check("no-panic", "crates/list", "2")]).await.unwrap();
    let other = hint(&database, THREE).await.unwrap();
    answer(&database, &other, found(vec![])).await.unwrap();
    looked(&database, vec![place("a.rs")]).await;
    let review = next(&database, None).await.unwrap();
    assert_eq!(files(&review), ["b.rs"]);
    agree(&database, &review, vec![Outcome::Closed("It is gone.".to_owned())]).await;
    assert_eq!(right_files(&database).await, ["a.rs"]);

    // With all of them found again, there is no review.
    push(&database, SHOP, "c3", &[check("no-panic", "crates/list", "3")]).await.unwrap();
    looked(&database, vec![place("a.rs")]).await;
    assert!(next(&database, None).await.is_none());
    assert_eq!(right_files(&database).await, ["a.rs"]);
}

#[sqlx::test]
async fn a_look_at_a_change_says_which_reports_it_touches(database: PgPool) {
    tables(&database).await;
    push(&database, SHOP, "c1", &code("p1")).await.unwrap();
    // The look at the full package needs no `touched`, and no report has a number there.
    let first = look(&database, ONE).await.unwrap();
    let refused = answer(&database, &first, touching(vec![], Some(vec![1]))).await.unwrap_err();
    assert!(refused.starts_with("`touched` has 1, and no report"), "{refused}");
    let places = vec![place("a.rs"), place("b.rs")];
    assert_eq!(answer(&database, &first, touching(places, None)).await.unwrap(), "Saved.");
    agree(&database, &next(&database, None).await.unwrap(), vec![right(), right()]).await;
    let of_hint = hint(&database, THREE).await.unwrap();
    answer(&database, &of_hint, found(vec![])).await.unwrap();

    push(&database, SHOP, "c2", &code("p2")).await.unwrap();
    let change = look(&database, ONE).await.unwrap();
    let numbers = numbers(&change, &["a.rs", "b.rs"]);
    let text = told(SHOP, from_ref(&change)).unwrap();
    for number in &numbers {
        assert!(text.contains(&format!(r#""number": {number}"#)), "{text}");
    }
    let refused = answer(&database, &change, touching(vec![], None)).await.unwrap_err();
    assert!(refused.contains("`found` needs `touched`"), "{refused}");
    let unknown = numbers[1] + 100;
    let other = touching(vec![], Some(vec![numbers[0], unknown]));
    let refused = answer(&database, &change, other).await.unwrap_err();
    assert!(refused.starts_with(&format!("`touched` has {unknown}, and no report")), "{refused}");

    // A hint has the same form, and moves nothing.
    let of_hint = hint(&database, THREE).await.unwrap();
    assert!(answer(&database, &of_hint, touching(vec![], None)).await.is_err());
    answer(&database, &of_hint, touching(vec![], Some(vec![numbers[0]]))).await.unwrap();

    answer(&database, &change, touching(vec![], Some(vec![numbers[1]]))).await.unwrap();
    let review = next(&database, None).await.unwrap();
    assert_eq!(files(&review), ["b.rs"]);
    agree(&database, &review, vec![right()]).await;
    assert!(next(&database, None).await.is_none());

    // With none, there is no review.
    push(&database, SHOP, "c3", &code("p3")).await.unwrap();
    looked_at_change(&database, vec![], &[]).await;
    assert!(next(&database, None).await.is_none());
    assert_eq!(right_files(&database).await, ["a.rs", "b.rs"]);
}

#[sqlx::test]
async fn a_look_that_does_not_count_still_says_what_its_change_touches(database: PgPool) {
    tables(&database).await;
    push(&database, SHOP, "c1", &code("p1")).await.unwrap();
    looked(&database, vec![place("a.rs"), place("b.rs")]).await;
    agree(&database, &next(&database, None).await.unwrap(), vec![right(), right()]).await;
    push(&database, SHOP, "c2", &code("p2")).await.unwrap();
    let change = look(&database, ONE).await.unwrap();
    push(&database, SHOP, "c3", &code("p3")).await.unwrap();
    let touched = Some(numbers(&change, &["a.rs"]));
    let said = answer(&database, &change, touching(vec![], touched)).await.unwrap();
    assert!(said.contains("the new code still needs a look"), "{said}");
    assert!(next(&database, Some(Kind::Review)).await.is_none());

    // The next look is only about what changed after that one.
    let change = look(&database, ONE).await.unwrap();
    assert_eq!(change.task.base.as_deref(), Some("c2"));
    answer(&database, &change, found(vec![])).await.unwrap();
    assert_eq!(files(&next(&database, None).await.unwrap()), ["a.rs"]);
}

#[sqlx::test]
async fn a_report_that_changed_during_its_review_has_one_more(database: PgPool) {
    tables(&database).await;
    push(&database, SHOP, "c1", &code("p1")).await.unwrap();
    looked(&database, vec![place("a.rs"), place("b.rs")]).await;
    let first = next(&database, None).await.unwrap();
    answer(&database, &first, Answer::Outcomes(vec![right(), right()])).await.unwrap();
    let old = second(&database).await.unwrap();

    // The correction of one report comes while an AI reads the old code. Its answer counts for the two.
    push(&database, SHOP, "c2", &code("p2")).await.unwrap();
    looked_at_change(&database, vec![], &["a.rs"]).await;
    assert!(next(&database, None).await.is_none());
    let outcomes = Answer::Outcomes(vec![right(), right()]);
    assert_eq!(answer(&database, &old, outcomes).await.unwrap(), "Saved.");
    assert_eq!(right_files(&database).await, ["a.rs", "b.rs"]);

    // The report that the change touches does not stay so.
    let review = next(&database, None).await.unwrap();
    assert_eq!((&*review.task.commit, files(&review)), ("c2", vec!["a.rs"]));
    agree(&database, &review, vec![Outcome::Closed("It has a check now.".to_owned())]).await;
    assert_eq!(right_files(&database).await, ["b.rs"]);
    assert!(next(&database, None).await.is_none());

    // A review that waits during the push reads the new code, so it is enough.
    push(&database, SHOP, "c3", &code("p3")).await.unwrap();
    looked_at_change(&database, vec![], &["b.rs"]).await;
    push(&database, SHOP, "c4", &code("p4")).await.unwrap();
    looked_at_change(&database, vec![], &["b.rs"]).await;
    let review = next(&database, None).await.unwrap();
    assert_eq!((&*review.task.commit, files(&review)), ("c4", vec!["b.rs"]));
    agree(&database, &review, vec![right()]).await;
    assert!(next(&database, None).await.is_none());
}

#[sqlx::test]
async fn a_look_adds_a_review_only_for_the_reports_that_are_in_none(database: PgPool) {
    tables(&database).await;
    let list = |hash| [check("no-panic", "crates/list", hash)];
    push(&database, SHOP, "c1", &list("1")).await.unwrap();
    looked(&database, vec![place("a.rs")]).await;
    // The review waits, the package changes, and a look ends.
    push(&database, SHOP, "c2", &list("2")).await.unwrap();
    looked(&database, vec![place("a.rs"), place("b.rs")]).await;
    let [one, two] = reviews(&database).await.try_into().ok().unwrap();
    assert_eq!((&*one.task.commit, files(&one)), ("c2", vec!["a.rs"]));
    assert_eq!((&*two.task.commit, files(&two)), ("c2", vec!["b.rs"]));
    assert!(next(&database, None).await.is_none());

    // The same while the two run.
    push(&database, SHOP, "c3", &list("3")).await.unwrap();
    looked(&database, vec![place("b.rs"), place("c.rs")]).await;
    let three = next(&database, None).await.unwrap();
    assert_eq!((&*three.task.commit, files(&three)), ("c3", vec!["c.rs"]));
    assert!(next(&database, None).await.is_none());

    // An AI gives one back. The next AI reads the newest code.
    fail(&database, &one.ticket, "no access").await.unwrap().unwrap();
    let one = next(&database, Some(Kind::Review)).await.unwrap();
    assert_eq!((&*one.task.commit, files(&one)), ("c3", vec!["a.rs"]));
    for review in [&one, &two, &three] {
        agree(&database, review, vec![right()]).await;
    }
    assert_eq!(checked(&database, SHOP, None).await.unwrap().0.len(), 3);
    assert!(next(&database, None).await.is_none());
}

#[sqlx::test]
async fn a_look_does_not_count_when_a_commit_comes_in_the_middle(database: PgPool) {
    tables(&database).await;
    push(&database, SHOP, "c1", &[check("no-panic", "crates/list", "1")]).await.unwrap();
    let old = look(&database, ONE).await.unwrap();
    let new = Check { package_hash: "p2".to_owned(), ..check("no-panic", "crates/list", "1") };
    assert_eq!(push(&database, SHOP, "c2", &[new]).await.unwrap(), 1);
    let said = answer(&database, &old, found(vec![place("b.rs")])).await.unwrap();
    assert!(said.contains("the new code still needs a look"), "{said}");
    assert_eq!(need(&database).await, 1);

    // The same model looks again, at what changed after the commit that it read.
    let again = look(&database, ONE).await.unwrap();
    assert_eq!((&*again.task.commit, again.task.base.as_deref()), ("c2", Some("c1")));
    answer(&database, &again, found(vec![place("a.rs")])).await.unwrap();
    // The review has the report of the old look too.
    let review = next(&database, None).await.unwrap();
    assert_eq!((&*review.task.commit, files(&review)), ("c2", vec!["b.rs", "a.rs"]));
}

#[sqlx::test]
async fn a_hint_never_moves_a_check(database: PgPool) {
    tables(&database).await;
    push(&database, SHOP, "c1", &[check("no-panic", "crates/list", "1")]).await.unwrap();
    let first = hint(&database, THREE).await.unwrap();
    assert_eq!(first.kind, Kind::Hint);
    assert!(hint(&database, THREE).await.is_none());
    // It reads the same text as a suspect task.
    let text = told(SHOP, from_ref(&first)).unwrap();
    assert!(text.contains(include_str!("../prompts/suspect.md")) && !text.contains("hint"));
    answer(&database, &first, found(vec![place("a.rs")])).await.unwrap();
    assert!(hint(&database, THREE).await.is_none());
    assert!(next(&database, Some(Kind::Review)).await.is_none());
    assert_eq!(need(&database).await, 1);
    let db = &mut *database.acquire().await.unwrap();
    let text = no_task(&[Kind::Hint], THREE, &left(db, SHOP, THREE).await.unwrap());
    assert!(
        text.ends_with(
            "NO hint TASK. glm-5 has no more hints to give, but this is not the end of the work: 1 checks wait for a \
             suspect task."
        ),
        "{text}"
    );

    // A model that gave a hint can do the suspect task too. A full check shows it no places of other models.
    let own = hint(&database, TWO).await.unwrap();
    assert!(own.reports.is_empty() && !told(SHOP, from_ref(&own)).unwrap().contains("a.rs"));
    answer(&database, &own, found(vec![])).await.unwrap();
    let late = hint(&database, "four").await.unwrap();
    let suspect = look(&database, TWO).await.unwrap();
    assert!(suspect.reports.is_empty() && suspect.task.base.is_none());
    // One model does it, and no other one.
    assert!(look(&database, ONE).await.is_none());
    answer(&database, &suspect, found(vec![place("b.rs")])).await.unwrap();
    assert!(look(&database, ONE).await.is_none());
    assert_eq!(need(&database).await, 0);
    let text = no_task(&[Kind::Suspect], ONE, &left(db, SHOP, ONE).await.unwrap());
    assert!(
        text.contains("NO suspect TASK. There is no work for deepseek-v4.1-flash-1214 now."),
        "{text}"
    );
    let review = next(&database, None).await.unwrap();
    assert_eq!((review.kind, files(&review)), (Kind::Review, vec!["a.rs", "b.rs"]));
    assert_eq!(review.task.model.as_deref(), Some(ONE));

    // A hint that comes after it: only its new places have a review, and the other review stays.
    answer(&database, &late, found(vec![place("a.rs"), place("c.rs")])).await.unwrap();
    let of_late = next(&database, None).await.unwrap();
    assert_eq!((of_late.kind, files(&of_late)), (Kind::Review, vec!["c.rs"]));
    agree(&database, &review, vec![right(), right()]).await;
    agree(&database, &of_late, vec![right()]).await;
    assert_eq!(checked(&database, SHOP, None).await.unwrap().0.len(), 3);
    // The model of the suspect look gives no hint for it, and another one can.
    assert!(hint(&database, TWO).await.is_none());
    assert!(hint(&database, ONE).await.is_some());
}

#[test]
fn a_model_gets_only_the_kinds_of_its_lists() {
    let models = models();
    assert_eq!(models.kinds(None, ONE).unwrap(), [Kind::Suspect, Kind::Review]);
    assert_eq!(models.kinds(None, TWO).unwrap(), [Kind::Decide]);
    assert_eq!(models.kinds(None, THREE).unwrap(), [Kind::Hint]);
    let written = model_name("openrouter/deepseek/DeepSeek-v4.1-flash-1214:floor");
    assert_eq!(models.kinds(Some(Kind::Review), &written).unwrap(), [Kind::Review]);
    for (asked, model, says) in [
        (
            Kind::Review,
            THREE,
            "glm-5 cannot do review tasks on this server, and can do only these kinds: hint.",
        ),
        (
            Kind::Review,
            TWO,
            "glm-5.4 cannot do review tasks on this server, and can do only these kinds: decide.",
        ),
        (
            Kind::Hint,
            ONE,
            "cannot do hint tasks on this server, and can do only these kinds: suspect, review.",
        ),
    ] {
        let refused = models.kinds(Some(asked), model).unwrap_err();
        assert!(refused.contains(says), "{refused}");
    }
    // A model of a step that is in the list for hints too gets a hint only when it asks.
    let both = Models { hint: vec![ONE.to_owned()], ..models };
    assert_eq!(both.kinds(None, ONE).unwrap(), [Kind::Suspect, Kind::Review]);
    assert_eq!(both.kinds(Some(Kind::Hint), ONE).unwrap(), [Kind::Hint]);

    // With no work, a model of a step reads nothing about hints.
    let left = Left { wait: 3, second_reviews: 2, ..Left::default() };
    let text = no_task(&[Kind::Decide], TWO, &left);
    assert!(
        text.contains("NO decide TASK. There is no work for glm-5.4 now.")
            && !text.contains("hint"),
        "{text}"
    );
}

#[test]
fn a_model_that_is_not_registered_gets_no_task() {
    let models = models();
    let kinds = [Kind::Hint, Kind::Suspect, Kind::Review, Kind::Decide];
    for asked in kinds.map(Some).into_iter().chain([None]) {
        // A name that is near is not the name.
        for name in ["deepseek-v4.1-flash", "glm-5.3", "opencode"] {
            let refused = models.kinds(asked, name).unwrap_err();
            let says = format!("the model {name} is not registered on this server");
            assert!(
                refused.contains(&says) && refused.contains("do not try another name"),
                "{refused}"
            );
            assert!(![ONE, TWO].iter().any(|known| refused.contains(known)), "{refused}");
        }
    }
}

#[test]
fn a_mistake_in_a_list_of_models_is_an_error() {
    assert_eq!(list("HINT_MODELS", "a,b , c").unwrap(), ["a", "b", "c"]);
    for (text, says) in [
        ("a,,b", "HINT_MODELS has an empty name"),
        (" ", "HINT_MODELS has an empty name"),
        ("a,", "HINT_MODELS has an empty name"),
        ("openrouter/A:free", "HINT_MODELS has the model `openrouter/A:free`: write it as `a`"),
    ] {
        let error = list("HINT_MODELS", text).unwrap_err().to_string();
        assert!(error.contains(says), "{error}");
    }
}

#[sqlx::test]
async fn a_model_that_stops_in_the_middle_did_no_look(database: PgPool) {
    tables(&database).await;
    push(&database, SHOP, "c1", &[check("no-panic", "crates/list", "1")]).await.unwrap();
    let lost = look(&database, ONE).await.unwrap();
    let late = "UPDATE jobs SET locked_until = now() - INTERVAL '1 second'";
    sqlx::query(late).execute(&database).await.unwrap();
    let failed = look(&database, ONE).await.unwrap();
    assert!(answer(&database, &lost, found(vec![])).await.is_err());
    fail(&database, &failed.ticket, "no access").await.unwrap().unwrap();

    // The task of a cancelled agent does not wait for another model.
    look(&database, ONE).await.unwrap();
    let open = || sqlx::query_scalar("SELECT id FROM jobs WHERE finished_at IS NULL");
    let cancelled: i64 = open().fetch_one(&database).await.unwrap();
    assert!(release(&database, SHOP, cancelled).await.unwrap());
    assert!(!release(&database, SHOP, cancelled).await.unwrap());
    assert!(open().fetch_optional(&database).await.unwrap().is_none());

    assert_eq!(need(&database).await, 1);
    looked(&database, vec![]).await;
    assert_eq!(need(&database).await, 0);
}

#[sqlx::test]
async fn a_check_that_a_model_failed_comes_after_the_others(database: PgPool) {
    tables(&database).await;
    let checks = ["a", "b"].map(|package| check("no-panic", package, "1"));
    push(&database, SHOP, "c1", &checks).await.unwrap();
    let package = |task: &Taken| task.task.check.package.clone();
    let bad = look(&database, ONE).await.unwrap();
    assert_eq!(package(&bad), "a");
    fail(&database, &bad.ticket, "no access").await.unwrap().unwrap();
    // Another model gets the failed one as before.
    let other = look(&database, TWO).await.unwrap();
    assert_eq!(package(&other), "a");
    fail(&database, &other.ticket, "no access").await.unwrap().unwrap();
    assert_eq!(package(&look(&database, ONE).await.unwrap()), "b");
    assert_eq!(package(&look(&database, ONE).await.unwrap()), "a");
}

#[sqlx::test]
async fn a_model_that_failed_a_check_three_times_does_not_get_it_again(database: PgPool) {
    tables(&database).await;
    push(&database, SHOP, "c1", &[check("no-panic", "crates/list", "1")]).await.unwrap();
    // A cancelled agent is no failure.
    look(&database, ONE).await.unwrap();
    let sql = "SELECT id FROM jobs WHERE finished_at IS NULL";
    let cancelled: i64 = sqlx::query_scalar(sql).fetch_one(&database).await.unwrap();
    assert!(release(&database, SHOP, cancelled).await.unwrap());
    let db = &mut *database.acquire().await.unwrap();
    // The failures of the two kinds of look count together.
    for kind in [Kind::Hint, Kind::Suspect, Kind::Suspect] {
        let task = next(&database, Some(kind)).await.unwrap();
        fail(&database, &task.ticket, "no access").await.unwrap().unwrap();
    }
    assert!(look(&database, ONE).await.is_none() && hint(&database, ONE).await.is_none());
    let text = no_task(&[Kind::Suspect], ONE, &left(db, SHOP, ONE).await.unwrap());
    assert!(
        text.contains("failed the 1 checks that wait, so another model must do them"),
        "{text}"
    );
    assert!(look(&database, TWO).await.is_some());

    push(&database, SHOP, "c2", &[check("no-panic", "crates/list", "2")]).await.unwrap();
    assert!(look(&database, ONE).await.is_some());
}

#[sqlx::test]
async fn agents_at_the_same_time_look_at_different_checks(database: PgPool) {
    tables(&database).await;
    let checks = ["a", "b", "c", "d", "e"].map(|package| check("no-panic", package, "1"));
    push(&database, SHOP, "c1", &checks).await.unwrap();
    let ask = async |kind: Kind, models: &[&'static str]| {
        let asks = models.iter().map(|model| {
            let (database, model) = (database.clone(), *model);
            tokio::spawn(async move {
                take(&database, SHOP, &[kind], model, ANA).await.unwrap().into_iter().next()
            })
        });
        let mut packages = Vec::new();
        for ask in asks.collect::<Vec<_>>() {
            packages.extend(ask.await.unwrap().map(|taken| taken.task.check.package));
        }
        packages.sort();
        packages
    };
    // Each check has one suspect look, of any model.
    let all = ["a", "b", "c", "d", "e"];
    assert_eq!(ask(Kind::Suspect, &[ONE, TWO, ONE, TWO, ONE, TWO, ONE, TWO]).await, all);
    // The hints of different models go to the checks with the fewest looks.
    assert_eq!(ask(Kind::Hint, &["v", "w", "x", "y", "z"]).await, all);
    // One model never gets the same check two times.
    assert_eq!(ask(Kind::Hint, &[THREE; 8]).await, all);
}

#[test]
fn the_same_model_has_one_name() {
    for written in [
        "openrouter/deepseek/deepseek-v4.1-flash-1214:floor",
        "deepseek/DeepSeek-V4.1-Flash-1214",
        " deepseek-v4.1-flash-1214 ",
    ] {
        assert_eq!(model_name(written), ONE);
    }
    assert_eq!(model_name("openrouter/"), "");
}

#[sqlx::test]
async fn an_old_answer_after_the_newer_one_has_a_review_of_its_own(database: PgPool) {
    tables(&database).await;
    let list = |hash| [check("no-panic", "crates/list", hash)];
    push(&database, SHOP, "c1", &list("1")).await.unwrap();
    let old = hint(&database, THREE).await.unwrap();
    push(&database, SHOP, "c2", &list("2")).await.unwrap();
    looked(&database, vec![place("a.rs")]).await;
    answer(&database, &old, found(vec![place("a.rs"), place("b.rs")])).await.unwrap();

    // The review of the newer look stays. The other one has only the new report, on the new code.
    let [one, two] = reviews(&database).await.try_into().ok().unwrap();
    assert_eq!((&*one.task.commit, files(&one)), ("c2", vec!["a.rs"]));
    assert_eq!((&*two.task.commit, files(&two)), ("c2", vec!["b.rs"]));
    agree(&database, &one, vec![right()]).await;
    agree(&database, &two, vec![right()]).await;
    assert_eq!(checked(&database, SHOP, None).await.unwrap().0.len(), 2);
}

/// The task of the second review of three places: the first one says right, right and wrong.
async fn second_review(database: &PgPool) -> Taken {
    push(database, SHOP, "c1", &[check("no-panic", "crates/list", "1")]).await.unwrap();
    looked(database, vec![place("a.rs"), place("b.rs"), place("c.rs")]).await;
    let first = next(database, None).await.unwrap();
    answer(database, &first, Answer::Outcomes(vec![right(), right(), wrong()])).await.unwrap();
    second(database).await.unwrap()
}

#[sqlx::test]
async fn the_verdicts_of_an_old_review_count(database: PgPool) {
    tables(&database).await;
    let second = second_review(&database).await;
    push(&database, SHOP, "c2", &[check("no-panic", "crates/list", "2")]).await.unwrap();
    let outcomes = Answer::Outcomes(vec![right(), wrong(), wrong()]);
    assert_eq!(answer(&database, &second, outcomes).await.unwrap(), "Saved.");
    let (open, waiting) = checked(&database, SHOP, None).await.unwrap();
    assert_eq!((open.len(), &*open[0].file, waiting), (1, "a.rs", 1));
    let decide = next(&database, None).await.unwrap();
    assert_eq!((decide.kind, files(&decide)), (Kind::Decide, vec!["b.rs"]));

    // The text of the rule changed, so the wrong report comes back when it is found again, also by a hint.
    let other = hint(&database, THREE).await.unwrap();
    answer(&database, &other, found(vec![place("c.rs")])).await.unwrap();
    looked(&database, vec![]).await;
    let first = next(&database, None).await.unwrap();
    assert_eq!(files(&first), ["a.rs", "c.rs"]);

    // The strong model still has the other report, and its answer counts.
    let said = answer(&database, &decide, Answer::Outcomes(vec![right()])).await.unwrap();
    assert_eq!(said, "Saved.");
    let (open, waiting) = checked(&database, SHOP, None).await.unwrap();
    assert_eq!((open.len(), waiting), (2, 0));
}

#[sqlx::test]
async fn a_review_that_lost_its_last_attempt_does_not_change_a_newer_one(database: PgPool) {
    tables(&database).await;
    let second = second_review(&database).await;
    push(&database, SHOP, "c2", &[check("no-panic", "crates/list", "2")]).await.unwrap();
    let look = look(&database, ONE).await.unwrap();
    let lost = "UPDATE jobs SET attempts = most_attempts, locked_until = now() - INTERVAL '1 second' WHERE lock_token = $1";
    sqlx::query(lost).bind(&second.ticket).execute(&database).await.unwrap();
    answer(&database, &look, found(vec![])).await.unwrap();
    // The answer comes before a `take` closes the task.
    let outcomes = Answer::Outcomes(vec![right(), right(), wrong()]);
    let said = answer(&database, &second, outcomes).await.unwrap();
    assert!(said.contains("a newer review has the same reports"), "{said}");
    let review = next(&database, None).await.unwrap();
    assert_eq!(files(&review), ["a.rs", "b.rs", "c.rs"]);
    agree(&database, &review, vec![Outcome::Closed("It is gone.".to_owned()); 3]).await;
    assert_eq!(checked(&database, SHOP, None).await.unwrap().0.len(), 0);
    assert!(next(&database, None).await.is_none());
}

#[sqlx::test]
async fn a_wrong_report_comes_back_only_with_a_new_text_of_the_rule(database: PgPool) {
    tables(&database).await;
    let review_of = async |rule: &str, package: &str| {
        let package_hash = package.to_owned();
        let check = Check { package_hash, ..check("no-panic", "crates/list", rule) };
        push(&database, SHOP, "c", &[check]).await.unwrap();
        looked(&database, vec![place("a.rs")]).await;
        next(&database, None).await
    };
    agree(&database, &review_of("r1", "p1").await.unwrap(), vec![wrong()]).await;
    assert!(review_of("r1", "p2").await.is_none());
    let review = review_of("r2", "p2").await.unwrap();
    assert_eq!((files(&review), &*review.reports[0].state), (vec!["a.rs"], "wrong"));
    // The verdict is now of the new text.
    agree(&database, &review, vec![wrong()]).await;
    assert!(review_of("r2", "p3").await.is_none());
}

#[sqlx::test]
async fn the_reports_of_a_package_or_a_rule_that_is_gone_close(database: PgPool) {
    tables(&database).await;
    let list = check("no-panic", "crates/list", "1");
    let gone = [check("no-panic", "crates/text", "1"), check("no-copy", "crates/list", "1")];
    push(&database, SHOP, "c1", &[from_ref(&list), &gone[..]].concat()).await.unwrap();
    for _ in 0..3 {
        looked(&database, vec![place("a.rs")]).await;
    }
    let mut reviews = Vec::new();
    while let Some(review) = next(&database, None).await {
        reviews.push(review);
    }
    // An AI has the review of the other rule during the push.
    let (mut reviews, held): (Vec<_>, Vec<_>) =
        reviews.into_iter().partition(|review| review.task.check.rule == "no-panic");
    reviews.sort_by_key(|review| review.task.check.package.clone());
    let [of_list, of_text] = &reviews[..] else { panic!("{} reviews", reviews.len()) };
    agree(&database, of_list, vec![right()]).await;
    agree(&database, of_text, vec![right()]).await;
    let open = async || {
        let (reports, waiting) = checked(&database, SHOP, None).await.unwrap();
        (reports.into_iter().map(|report| report.package).collect::<Vec<_>>(), waiting)
    };
    let all = (vec!["crates/list".to_owned(), "crates/text".to_owned()], 1);
    assert_eq!(open().await, all);

    // With no checks, and with a push of another repository, nothing closes.
    push(&database, SHOP, "c2", &[]).await.unwrap();
    push(&database, "acme/other", "c2", from_ref(&list)).await.unwrap();
    assert_eq!(open().await, all);

    // An AI looks at a package during the push too.
    let other = hint(&database, TWO).await.unwrap();
    let other = if other.task.check.package == "crates/list" && other.task.check.rule == "no-panic"
    {
        hint(&database, TWO).await.unwrap()
    } else {
        other
    };
    push(&database, SHOP, "c3", &[list]).await.unwrap();
    let late = [(&held[0], Answer::Outcomes(vec![right()])), (&other, found(vec![place("b.rs")]))];
    for (task, late) in late {
        let refused = answer(&database, task, late).await.unwrap_err();
        assert!(refused.contains("is not in repolice now"), "{refused}");
    }
    assert!(next(&database, None).await.is_none() && second(&database).await.is_none());
    assert_eq!(open().await, (vec!["crates/list".to_owned()], 0));
    // Only the archive of the pages has them.
    let closed = Find { verdict: Some(Verdict::Closed), ..Find::default() };
    assert!(reports::list(&database, &closed).await.unwrap().rows.is_empty());
    let sums = reports::sums(&database, None, None, false).await.unwrap();
    assert!(sums.iter().all(|sum| sum.package == "crates/list" && sum.rule == "no-panic"));
    let archive = Find { archived: Some(true), ..Find::default() };
    let archive = reports::list(&database, &archive).await.unwrap();
    assert_eq!(archive.rows.len(), 2);
    assert_eq!(archive.sums.iter().filter(|sum| sum.archived).count(), 2);
    assert!(reports::finding(&database, archive.rows[0].id).await.unwrap().unwrap().archived);
    // Nobody looks at their checks.
    assert_eq!(hint(&database, THREE).await.unwrap().task.check.package, "crates/list");
    assert!(hint(&database, THREE).await.is_none());

    // The package comes back with other code: a full look, so its closed report can open again.
    let text = Check { package_hash: "new".to_owned(), ..check("no-panic", "crates/text", "1") };
    push(&database, SHOP, "c4", &[check("no-panic", "crates/list", "1"), text]).await.unwrap();
    let task = look(&database, ONE).await.unwrap();
    assert_eq!((&*task.task.check.package, &task.task.base), ("crates/text", &None));
    answer(&database, &task, found(vec![place("a.rs")])).await.unwrap();
    let review = next(&database, None).await.unwrap();
    agree(&database, &review, vec![right()]).await;
    assert_eq!(right_files(&database).await, ["a.rs", "a.rs"]);
}

#[sqlx::test]
async fn each_model_looks_at_what_changed_after_its_own_last_look(database: PgPool) {
    tables(&database).await;
    let pushed = async |commit: &str, rule: &str| {
        let package_hash = commit.to_owned();
        let check = Check { package_hash, ..check("no-panic", "crates/list", rule) };
        push(&database, SHOP, commit, &[check]).await.unwrap();
    };
    let suspect = async |commit: &str, rule: &str| {
        pushed(commit, rule).await;
        look(&database, ONE).await.unwrap()
    };
    let first = suspect("c1", "r1").await;
    assert_eq!(first.task.base, None);
    assert!(!told(SHOP, from_ref(&first)).unwrap().contains("git diff"));
    answer(&database, &first, found(vec![place("a.rs")])).await.unwrap();

    let second = suspect("c2", "r1").await;
    let text = told(SHOP, from_ref(&second)).unwrap();
    assert!(text.contains("Difference: git diff c1 c2 -- crates/list\n"), "{text}");
    // Each task has a folder of its own, with the files of its commit.
    let folder = |task: &Taken, commit: &str| {
        let text = told(SHOP, from_ref(task)).unwrap();
        let (_, rest) = text.split_once("git worktree add --detach ").unwrap();
        let (folder, rest) = rest.split_once(' ').unwrap();
        assert!(rest.starts_with(&format!("{commit}\n")) && text.contains("-exec rm -rf '{}' +"));
        folder.to_owned()
    };
    assert_ne!(folder(&first, "c1"), folder(&second, "c2"));
    assert!(text.contains(r#""file": "a.rs""#), "{text}");
    // The other model never looked at this package.
    let other = hint(&database, TWO).await.unwrap();
    assert_eq!(other.task.base, None);
    answer(&database, &other, found(vec![])).await.unwrap();
    // A task that failed checked nothing.
    fail(&database, &second.ticket, "no access").await.unwrap().unwrap();
    let third = suspect("c3", "r1").await;
    assert_eq!(third.task.base.as_deref(), Some("c1"));
    assert_eq!(hint(&database, TWO).await.unwrap().task.base.as_deref(), Some("c2"));

    // The answer of the third one comes after that of the fourth one, and the fourth one is still the newest.
    let fourth = suspect("c4", "r1").await;
    assert_eq!(fourth.task.base.as_deref(), Some("c1"));
    answer(&database, &fourth, found(vec![])).await.unwrap();
    answer(&database, &third, found(vec![])).await.unwrap();
    // A hint starts at the last look of each kind.
    pushed("c5", "r1").await;
    let own = hint(&database, ONE).await.unwrap();
    assert_eq!(own.task.base.as_deref(), Some("c4"));
    answer(&database, &own, found(vec![])).await.unwrap();
    // The suspect look of the same model is about the same change, and not about nothing.
    assert_eq!(look(&database, ONE).await.unwrap().task.base.as_deref(), Some("c4"));
    assert_eq!(suspect("c6", "r2").await.task.base, None);
}

#[sqlx::test]
async fn a_quiet_package_has_one_full_check_after_its_changes(database: PgPool) {
    tables(&database).await;
    let list = |commit: &str| {
        let package_hash = commit.to_owned();
        Check { package_hash, ..check("no-panic", "crates/list", "1") }
    };
    let pushed = async |commit: &str| push(&database, SHOP, commit, &[list(commit)]).await.unwrap();
    let hours_pass = async || {
        let old = "UPDATE checks SET changed_at = changed_at - INTERVAL '4 hours'";
        sqlx::query(old).execute(&database).await.unwrap();
    };
    // The first looks are about the full package.
    pushed("c1").await;
    looked(&database, vec![]).await;
    hours_pass().await;
    assert_eq!(pushed("c1").await, 0);

    // The suspect look at the change comes first. A hint is not enough.
    pushed("c2").await;
    let other = hint(&database, TWO).await.unwrap();
    answer(&database, &other, found(vec![])).await.unwrap();
    hours_pass().await;
    assert_eq!(pushed("c2").await, 0);
    looked(&database, vec![]).await;
    // Four hours are not enough for a push that says 24.
    assert_eq!(push_after(24, &database, SHOP, "c2", &[list("c2")]).await.unwrap(), 0);
    assert_eq!(pushed("c2").await, 1);
    assert_eq!(pushed("c2").await, 0);

    // A change before the full check starts takes its place, and the hours start again.
    assert_eq!(pushed("c3").await, 1);
    let change = look(&database, ONE).await.unwrap();
    assert_eq!(change.task.base.as_deref(), Some("c2"));
    answer(&database, &change, found(vec![place("a.rs")])).await.unwrap();
    let review = next(&database, None).await.unwrap();
    agree(&database, &review, vec![right()]).await;
    assert_eq!(pushed("c3").await, 0);
    hours_pass().await;
    // A hint about the change that ends when the full check is due is no hint about the full package.
    let other = hint(&database, TWO).await.unwrap();
    assert_eq!(other.task.base.as_deref(), Some("c2"));
    assert_eq!(pushed("c3").await, 1);
    let said = answer(&database, &other, found(vec![])).await.unwrap();
    assert!(said.contains("its full check is due now"), "{said}");
    assert_eq!(hint(&database, TWO).await.unwrap().task.base, None);

    // It is behind a new check of another package.
    let checks = [list("c3"), check("no-panic", "crates/text", "1")];
    assert_eq!(push(&database, SHOP, "c3", &checks).await.unwrap(), 1);
    let text = look(&database, ONE).await.unwrap();
    assert_eq!(text.task.check.package, "crates/text");
    answer(&database, &text, found(vec![])).await.unwrap();
    let full = look(&database, ONE).await.unwrap();
    assert_eq!((&*full.task.check.package, &full.task.base), ("crates/list", &None));
    answer(&database, &full, found(vec![place("a.rs"), place("b.rs")])).await.unwrap();
    // Its review is a new one, also with the same hashes. The report that it found again is still right.
    let review = next(&database, None).await.unwrap();
    assert_eq!(files(&review), ["b.rs"]);
    agree(&database, &review, vec![right()]).await;
    hours_pass().await;
    assert_eq!(push(&database, SHOP, "c3", &checks).await.unwrap(), 0);
}

#[sqlx::test]
async fn one_ai_gets_the_tasks_of_a_batch_together(database: PgPool) {
    tables(&database).await;
    let changed = Check { package_hash: "new".to_owned(), ..check("no-panic", "crates/list", "1") };
    let packages = ["crates/list", "crates/map", "crates/text"];
    let checks = packages.map(|package| check("no-panic", package, "1"));
    push(&database, SHOP, "c1", &checks).await.unwrap();
    // To be in a batch is no change of a check.
    let pushed = async |commit: &str, checks: &[Check]| {
        let batching = json!({ "packages": { "small": ["crates/list", "crates/text"] } });
        let hashes = checks.iter().map(|one| (one.package.clone(), one.package_hash.clone()));
        let sent = Push {
            full_after_hours: 24,
            skip_test_changes: true,
            product_hashes: hashes.collect(),
            batching: serde_json::from_value(batching).unwrap(),
            checks: Checks { commit: commit.to_owned(), checks: checks.to_vec() },
        };
        checks::push(&database, SHOP, &sent).await.unwrap()
    };
    assert_eq!(pushed("c1", &checks).await, 0);
    let taken =
        async |kind: Kind, model: &str| take(&database, SHOP, &[kind], model, ANA).await.unwrap();
    let packages = |tasks: &[Taken]| {
        tasks.iter().map(|task| task.task.check.package.clone()).collect::<Vec<_>>()
    };
    let tasks = taken(Kind::Suspect, ONE).await;
    assert_eq!(packages(&tasks), ["crates/list", "crates/text"]);
    let text = told(SHOP, &tasks).unwrap();
    for part in
        ["You have more than one task", "# Task 2 of 2", &*tasks[0].ticket, &*tasks[1].ticket]
    {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(!text.contains("# The change"));
    assert_eq!(text.matches("git worktree add").count(), 1);

    // Each one has an answer of its own, and the folder stays until the last one.
    let tools = Tools::new(Arc::new(config()), database.clone());
    let sent = async |task: &Taken, file: &str| {
        let answer = found(vec![place(file)]);
        call(&tools, "done", json!({ "ticket": task.ticket, "answer": answer })).await.text
    };
    let said = sent(&tasks[0], "a.rs").await;
    assert!(said.contains("1 of them have no answer yet") && !said.contains("rm -rf"), "{said}");
    let said = sent(&tasks[1], "b.rs").await;
    let folder = format!("rm -rf /tmp/repolice/{}\n", checks::folder(&tasks[0].ticket));
    assert!(said.contains(&folder), "{said}");

    // The reviews too. A task that comes back is alone, and no more in the count of the others.
    let tasks = taken(Kind::Review, ONE).await;
    assert_eq!(packages(&tasks), ["crates/list", "crates/text"]);
    let [list, text] = &tasks[..] else { panic!() };
    assert_eq!((files(list), files(text)), (vec!["a.rs"], vec!["b.rs"]));
    let still = fail(&database, &text.ticket, "no disk").await.unwrap().unwrap();
    assert_eq!(still.tasks, 1);
    answer(&database, list, Answer::Outcomes(vec![right()])).await.unwrap();
    assert_eq!(packages(&taken(Kind::Review, ONE).await), ["crates/text"]);
    assert_eq!(packages(&taken(Kind::Review, FOUR).await), ["crates/list"]);

    // A change of one package asks for nothing in the others.
    assert_eq!(packages(&taken(Kind::Suspect, ONE).await), ["crates/map"]);
    let [_, map, text] = checks;
    assert_eq!(pushed("c2", &[changed, map, text]).await, 1);
    let tasks = taken(Kind::Suspect, ONE).await;
    assert_eq!(packages(&tasks), ["crates/list"]);
    assert!(tasks[0].task.base.is_some() && tasks[0].task.batch.is_none());
}

#[sqlx::test]
async fn the_overview_says_where_each_look_is(database: PgPool) {
    tables(&database).await;
    let checks =
        ["crates/list", "crates/map", "crates/text"].map(|one| check("no-panic", one, "1"));
    push(&database, SHOP, "c1", &checks).await.unwrap();
    looked(&database, vec![]).await;
    look(&database, ONE).await.unwrap();
    let steps: Vec<_> =
        checks::all(&database, SHOP).await.unwrap().iter().map(|of| of.look).collect();
    assert_eq!(steps, [Step::Done, Step::Runs, Step::Waits]);
}

#[sqlx::test]
async fn the_overview_says_where_each_review_is(database: PgPool) {
    tables(&database).await;
    push(&database, SHOP, "c1", &code("p1")).await.unwrap();
    let steps = async || {
        let [check] = &checks::all(&database, SHOP).await.unwrap()[..] else { panic!() };
        [check.look, check.first, check.second, check.decision]
    };
    use Step::{Done, Runs, Waits};
    looked(&database, vec![place("a.rs")]).await;
    assert_eq!(steps().await, [Done, Waits, Done, Done]);
    let first = next(&database, None).await.unwrap();
    assert_eq!(steps().await, [Done, Runs, Done, Done]);
    // The code changes during the review.
    push(&database, SHOP, "c2", &code("p2")).await.unwrap();
    answer(&database, &first, Answer::Outcomes(vec![right()])).await.unwrap();
    assert_eq!(steps().await, [Waits, Done, Waits, Done]);
    let second = second(&database).await.unwrap();
    answer(&database, &second, Answer::Outcomes(vec![wrong()])).await.unwrap();
    assert_eq!(steps().await, [Waits, Done, Done, Waits]);
}

#[sqlx::test]
async fn one_ai_gets_all_the_reviews_of_a_check(database: PgPool) {
    tables(&database).await;
    push(&database, SHOP, "c1", &code("p1")).await.unwrap();
    looked(&database, vec![place("a.rs")]).await;
    push(&database, SHOP, "c2", &code("p2")).await.unwrap();
    looked_at_change(&database, vec![place("b.rs")], &[]).await;
    let tasks = take(&database, SHOP, &[Kind::Review], ONE, ANA).await.unwrap();
    assert_eq!(tasks.iter().flat_map(files).collect::<Vec<_>>(), ["a.rs", "b.rs"]);
    assert!(take(&database, SHOP, &[Kind::Review], FOUR, ANA).await.unwrap().is_empty());
}

#[sqlx::test]
async fn a_right_report_is_outdated_until_a_look_reads_the_new_code(database: PgPool) {
    tables(&database).await;
    push(&database, SHOP, "c1", &code("p1")).await.unwrap();
    let state = async || {
        let [look] = &checks::of_package(&database, SHOP, "crates/list").await.unwrap()[..] else {
            panic!()
        };
        let sums = reports::sums(&database, Some(&SHOP.to_owned()), None, false).await.unwrap();
        let commit = look.last.as_ref().map(|last| last.commit.clone());
        (look.because, commit, sums.iter().map(|sum| sum.outdated).collect::<Vec<_>>())
    };
    assert_eq!(state().await, (Some(Because::New), None, vec![]));
    looked(&database, vec![place("a.rs")]).await;
    let review = next(&database, None).await.unwrap();
    agree(&database, &review, vec![right()]).await;
    assert_eq!(state().await, (None, Some("c1".to_owned()), vec![false]));
    push(&database, SHOP, "c2", &code("p2")).await.unwrap();
    assert_eq!(state().await, (Some(Because::Code), Some("c1".to_owned()), vec![true]));
    let outdated = |is| Find { outdated: Some(is), ..Find::default() };
    assert_eq!(reports::list(&database, &outdated(true)).await.unwrap().rows.len(), 1);
    assert_eq!(reports::list(&database, &outdated(false)).await.unwrap().rows.len(), 0);
    // The look says that the change does not touch it.
    looked_at_change(&database, vec![], &[]).await;
    assert_eq!(state().await, (None, Some("c2".to_owned()), vec![false]));
}

#[sqlx::test]
async fn a_change_of_only_tests_needs_a_look_only_when_the_push_says_so(database: PgPool) {
    tables(&database).await;
    let pushed = async |skip_test_changes: bool, all: &str, product: &str| {
        let checks =
            vec![Check { package_hash: all.to_owned(), ..check("no-panic", "crates/list", "1") }];
        let sent = Push {
            full_after_hours: 24,
            skip_test_changes,
            product_hashes: [("crates/list".to_owned(), product.to_owned())].into(),
            batching: Batching::default(),
            checks: Checks { commit: format!("{all}-{product}"), checks },
        };
        checks::push(&database, SHOP, &sent).await.unwrap()
    };
    assert_eq!(pushed(true, "a1", "p1").await, 1);
    looked(&database, vec![]).await;
    // A check of before the second hash gets it with no look.
    sqlx::query("UPDATE checks SET product_hash = ''").execute(&database).await.unwrap();
    assert_eq!(pushed(true, "a1", "p1").await, 0);

    assert_eq!(pushed(true, "a2", "p1").await, 0);
    assert_eq!(need(&database).await, 0);
    // The change of the tests is not lost, and the other value has nothing new after its look.
    assert_eq!(pushed(false, "a2", "p1").await, 1);
    looked_at_change(&database, vec![], &[]).await;
    assert_eq!((pushed(true, "a2", "p1").await, pushed(false, "a2", "p1").await), (0, 0));
    assert_eq!(pushed(true, "a3", "p2").await, 1);
}

/// The migration runs on the jobs of a real queue: nothing of them is lost.
#[sqlx::test(migrations = false)]
async fn the_suspect_jobs_of_before_become_checks(database: PgPool) {
    tables(&database).await;
    let migrator = sqlx::migrate!();
    migrator.run_to(3, &database).await.unwrap();
    let add = async |name: &str, package: &str, commit: &str, more: Value, state: &str| {
        let mut data = json!({
            "commit": commit, "rule": "no-panic", "package": package, "rule_hash": "r1", "package_hash": commit,
        });
        data.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let sql = "INSERT INTO jobs (queue, name, key, \"group\", priority, most_attempts, attempts, data, added_at, lock_token,
                locked_until, finished_at, result)
              SELECT $1, $2, concat($2::TEXT, $3::JSONB), '', 0, 3, 1, $3, now() - INTERVAL '1 day',
                CASE WHEN $4 = 'active' THEN 'ticket' END, CASE WHEN $4 = 'active' THEN now() + INTERVAL '1 hour' END,
                CASE WHEN $4 = 'completed' THEN now() END, CASE WHEN $4 = 'completed' THEN '{}'::JSONB END";
        let job = sqlx::query(sql).bind(SHOP).bind(name).bind(data).bind(state);
        job.execute(&database).await.unwrap();
    };
    let sql = "INSERT INTO reports (repository, rule, package, file, code, sentence, fact, state, why, reviewed_at)
                 VALUES ($1, 'no-panic', 'changed', 'a.rs', 'x', 'y', 'z', 'closed', 'w', now()) RETURNING id";
    let report: i64 = sqlx::query_scalar(sql).bind(SHOP).fetch_one(&database).await.unwrap();
    add("suspect", "changed", "c1", json!({}), "completed").await;
    add("suspect", "changed", "c2", json!({ "base": "c1" }), "completed").await;
    add("review", "changed", "c2", json!({ "reports": [report] }), "waiting").await;
    add("suspect", "full", "c1", json!({}), "completed").await;
    add("suspect", "quiet", "c2", json!({ "base": "c1" }), "completed").await;
    add("suspect", "quiet", "c2", json!({ "full": true }), "waiting").await;
    add("suspect", "runs", "c2", json!({}), "active").await;
    add("suspect", "waits", "c1", json!({ "full": true }), "completed").await;
    add("suspect", "waits", "c2", json!({}), "waiting").await;
    migrator.run(&database).await.unwrap();

    let sql = "SELECT package, commit, suspected_by, had_difference, is_full, changed_at < now() - INTERVAL '1 hour' FROM checks ORDER BY 1";
    let checks: Vec<(String, String, Option<String>, bool, bool, bool)> =
        sqlx::query_as(sql).fetch_all(&database).await.unwrap();
    let row = |package: &str, commit: &str, is_done: bool, had_difference, is_full| {
        let suspected_by = is_done.then(|| ONE.to_owned());
        (package.to_owned(), commit.to_owned(), suspected_by, had_difference, is_full, true)
    };
    assert_eq!(
        checks,
        [
            row("changed", "c2", true, true, false),
            row("full", "c1", true, false, false),
            row("quiet", "c2", false, false, true),
            row("runs", "c2", false, false, false),
            row("waits", "c2", false, false, false),
        ]
    );
    let sql = "SELECT concat_ws(' ', name, data->>'package', data->>'model') FROM jobs WHERE result IS NULL ORDER BY id";
    let open: Vec<String> = sqlx::query_scalar(sql).fetch_all(&database).await.unwrap();
    assert_eq!(open, ["review changed", &format!("suspect runs {ONE}")]);

    // The AI that had a task ends it. The next look is about what changed after the last one.
    assert_eq!(done(&database, "ticket", &found(vec![])).await.unwrap().unwrap().said, "Saved.");
    let waits = look(&database, ONE).await.unwrap();
    assert_eq!((&*waits.task.check.package, waits.task.base.as_deref()), ("waits", Some("c1")));
    let quiet = look(&database, ONE).await.unwrap();
    assert_eq!((&*quiet.task.check.package, quiet.task.base), ("quiet", None));
    assert!(look(&database, ONE).await.is_none());
    // The package changes. The review that waited stays, with its closed report, and is about the new code.
    push(&database, SHOP, "c3", &[check("no-panic", "changed", "1")]).await.unwrap();
    looked(&database, vec![]).await;
    let review = next(&database, Some(Kind::Review)).await.unwrap();
    assert_eq!(
        (review.task.reports.clone(), next(&database, Some(Kind::Review)).await.is_none()),
        (vec![report], true)
    );
    assert_eq!(review.task.commit, "c3");
}

#[sqlx::test]
async fn with_no_sign_in_there_is_no_queue(database: PgPool) {
    tables(&database).await;
    let pool = database.clone();
    let config = config();
    push(&database, SHOP, "c1", &[check("no-panic", "crates/list", "1")]).await.unwrap();
    let app = router(&Server::new(config, web_app(), database).unwrap());
    let send = async |request: Request<Body>| app.clone().oneshot(request).await.unwrap();

    for token in [None, Some("Bearer mine")] {
        let mut request = Request::post("/mcp").header(header::HOST, "app.test");
        if let Some(token) = token {
            request = request.header(header::AUTHORIZATION, token);
        }
        let refused = send(request.body(Body::empty()).unwrap()).await;
        assert_eq!(refused.status(), StatusCode::UNAUTHORIZED);
        let challenge = refused.headers()[header::WWW_AUTHENTICATE].to_str().unwrap();
        let about = "https://app.test/.well-known/oauth-protected-resource/mcp";
        assert!(challenge.contains(about), "{challenge}");
    }
    let pause = Request::post("/actions/queue/pause")
        .header(header::ORIGIN, "https://app.test")
        .body(Body::from(r#"{ "queue": "acme/shop", "stop": true }"#));
    send(pause.unwrap()).await;
    assert!(!checks::is_paused(&pool, SHOP).await.unwrap());
    for path in
        ["/", "/overview", "/queue", "/jobs/1", "/reports", "/reports/1", "/activity", "/connect"]
    {
        let page = send(Request::get(path).body(Body::empty()).unwrap()).await;
        let page = to_bytes(page.into_body(), usize::MAX).await.unwrap();
        let page = str::from_utf8(&page).unwrap();
        assert!(
            page.contains("\"Welcome\"")
                && page.contains("/login?next=")
                && !page.contains("crates/list"),
            "{page}"
        );
    }
}

#[sqlx::test]
async fn a_url_of_push_adds_checks_for_five_minutes(database: PgPool) {
    tables(&database).await;
    let config = config();
    let secret = config.token_signing_secret.clone();
    let url = push::url(&config, SHOP.to_owned()).unwrap();
    let app = router(&Server::new(config, web_app(), database.clone()).unwrap());
    let checks =
        Checks { commit: "c1".to_owned(), checks: vec![check("no-panic", "crates/list", "1")] };
    let product_hashes = [("crates/list".to_owned(), "p".to_owned())].into();
    let checks = Push {
        full_after_hours: 24,
        skip_test_changes: true,
        product_hashes,
        batching: Batching::default(),
        checks,
    };
    let send = async |path: &str| {
        let request = Request::post(path).header(header::CONTENT_TYPE, "application/json");
        let request = request.body(Body::from(serde_json::to_vec(&checks).unwrap())).unwrap();
        let answer = app.clone().oneshot(request).await.unwrap();
        let status = answer.status();
        let body = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    };

    // An old key, and a key of another use.
    let old = || Key { repository: SHOP.to_owned(), expires_at: 1 };
    let other = Key { expires_at: i64::MAX, ..old() };
    for key in [
        seal_value(&secret, Use::Push, "", &old()).unwrap(),
        seal_value(&secret, Use::Client, "", &other).unwrap(),
        "mine".to_owned(),
    ] {
        assert_eq!(send(&format!("/push/{key}")).await.0, StatusCode::FORBIDDEN);
    }
    assert!(next(&database, None).await.is_none());
    // Only the key that this server made is in the log: another one can come from anyone.
    let rows = logged(&database, CallFind::default()).await;
    let [row] = &rows[..] else { panic!("{rows:?}") };
    assert_eq!(
        (&*row.tool, row.ending, row.repository.as_deref()),
        ("upload", Ending::Refused, Some(SHOP))
    );

    let path = url.strip_prefix("https://app.test").unwrap();
    let added = send(path).await;
    assert_eq!(added, (StatusCode::OK, "acme/shop: 1 of 1 checks need a new look.\n".to_owned()));
    assert_eq!(next(&database, None).await.unwrap().task.check.package, "crates/list");

    let wrong = Request::post(path).header(header::CONTENT_TYPE, "application/json");
    let wrong = app.clone().oneshot(wrong.body(Body::from("{}")).unwrap()).await.unwrap();
    assert_eq!(wrong.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let rows = logged(&database, CallFind::default()).await;
    assert!(
        rows[0].ending == Ending::Invalid && rows[0].said.contains("missing field"),
        "{rows:?}"
    );
    assert_eq!((rows[1].ending, &*rows[1].said), (Ending::Ok, added.1.trim()));
    assert_eq!(
        rows[1].input,
        json!({ "repository": SHOP, "commit": "c1", "checks": 1, "full_after_hours": 24, "skip_test_changes": true })
    );
    assert!(!log_text(&database).await.contains(path.strip_prefix("/push/").unwrap()));
    let last =
        async |repository: &str| last_push(&database, Some(&repository.to_owned())).await.unwrap();
    assert_eq!(last(SHOP).await.unwrap().commit, "c1");
    assert!(last("acme/other").await.is_none());
}

/// The calls in the log, the newest first.
async fn logged(database: &PgPool, find: CallFind) -> Vec<Call> {
    calls(database, &find).await.unwrap().rows
}

/// All that the log has.
async fn log_text(database: &PgPool) -> String {
    let sql = "SELECT COALESCE(string_agg(calls::TEXT, ' '), '') FROM calls";
    sqlx::query_scalar(sql).fetch_one(database).await.unwrap()
}

/// Calls a tool as the MCP server does it.
async fn call(tools: &Tools, tool: &'static str, input: Value) -> Said {
    let input: Map<String, Value> = serde_json::from_value(input).unwrap();
    tools.call(tool, input, &Person { email: ANA.to_owned() }).await.unwrap()
}

#[sqlx::test]
async fn each_call_is_in_the_log_with_no_secret(database: PgPool) {
    tables(&database).await;
    let checks = ["a", "b"].map(|package| check("no-panic", package, "1"));
    push(&database, SHOP, "c1", &checks).await.unwrap();
    let tools = Tools::new(Arc::new(config()), database.clone());
    let newest = async || logged(&database, CallFind::default()).await.remove(0);
    let ticket_of = |said: &Said| {
        let line = said.text.lines().next().unwrap();
        line.strip_prefix("Ticket: ").unwrap().to_owned()
    };
    let take = json!({ "repository": SHOP, "model": format!("openrouter/deepseek/{ONE}:floor") });

    // An input with a wrong form. Of a field that nobody knows, only the name is there.
    call(&tools, "take", json!({ "repository": SHOP, "modle": "my-secret" })).await;
    let row = newest().await;
    assert_eq!((&*row.tool, row.ending), ("take", Ending::Invalid));
    assert_eq!((row.repository.as_deref(), row.model, row.job), (Some(SHOP), None, None));
    assert_eq!(row.person.as_deref(), Some(ANA));
    assert_eq!(row.input, json!({ "repository": SHOP, "modle": "not saved" }));
    assert!(row.said.contains("unknown field `modle`"), "{}", row.said);

    // No task, and a model that is not registered.
    call(&tools, "take", json!({ "repository": "acme/other", "model": ONE })).await;
    let row = newest().await;
    assert_eq!((row.ending, row.repository.as_deref()), (Ending::Empty, Some("acme/other")));
    assert_eq!(row.said, format!("NO open TASK. There is no work for {ONE} now."));
    call(&tools, "take", json!({ "repository": SHOP, "model": "OpenCode" })).await;
    let row = newest().await;
    assert_eq!((row.ending, row.model.as_deref()), (Ending::Refused, Some("opencode")));

    // A task: the line, and not the prompt.
    let task = call(&tools, "take", take.clone()).await;
    let ticket = ticket_of(&task);
    let row = newest().await;
    let job = row.job.unwrap();
    assert_eq!((row.ending, row.model.as_deref(), row.has_job), (Ending::Ok, Some(ONE), true));
    assert_eq!(row.said, format!("Task {job}: suspect no-panic a."));

    // The ticket gives the job. The answer is there only when it is not in the job.
    let wrong = json!({ "outcomes": [{ "right": format!("I have {ticket}.") }] });
    call(&tools, "done", json!({ "ticket": ticket, "answer": wrong })).await;
    let row = newest().await;
    assert_eq!(
        (row.ending, row.job, row.repository.as_deref()),
        (Ending::Refused, Some(job), Some(SHOP))
    );
    assert_eq!(row.model.as_deref(), Some(ONE));
    let kept = json!({ "outcomes": [{ "right": "I have (hidden)." }] });
    assert_eq!(row.input, json!({ "ticket": "not saved", "answer": kept }));
    let right = json!({ "ticket": ticket, "answer": found(vec![]) });
    call(&tools, "done", right.clone()).await;
    let row = newest().await;
    assert_eq!((row.ending, row.job), (Ending::Ok, Some(job)));
    assert_eq!(row.input, json!({ "ticket": "not saved", "answer": "in the job" }));
    assert!(
        row.said.starts_with("Saved. Done: found 0 places in ") && !row.said.contains("rm -rf"),
        "{}",
        row.said
    );
    call(&tools, "done", right).await;
    let row = newest().await;
    assert!(row.ending == Ending::Refused && row.said.starts_with("No open task"), "{row:?}");

    // `release` deletes a look, and the log still has its number.
    let second = ticket_of(&call(&tools, "take", take.clone()).await);
    let job = newest().await.job.unwrap();
    call(&tools, "release", json!({ "repository": SHOP, "number": second })).await;
    assert_eq!(newest().await.ending, Ending::Invalid);
    call(&tools, "release", json!({ "repository": SHOP, "number": job })).await;
    let row = newest().await;
    assert_eq!((row.ending, row.job, row.has_job), (Ending::Ok, Some(job), false));
    let third = ticket_of(&call(&tools, "take", take.clone()).await);
    // Postgres has no text with this letter, so the call fails. The log has it too.
    let why = json!({ "ticket": third, "why": format!("{third}\0 does not work") });
    let person = Person { email: ANA.to_owned() };
    assert!(tools.call("fail", why.as_object().unwrap().clone(), &person).await.is_err());
    let row = newest().await;
    assert_eq!((row.ending, &*row.said), (Ending::Error, "repolice failed: its log has the error"));
    assert_eq!(row.input["why"], "(hidden) does not work");
    call(&tools, "fail", json!({ "ticket": third, "why": "no access" })).await;
    let row = newest().await;
    assert_eq!((row.ending, &row.input["why"]), (Ending::Ok, &json!("no access")));

    let url = call(&tools, "push", json!({ "repository": SHOP })).await.text;
    let url = url.split_whitespace().find(|word| word.contains("/push/")).unwrap();
    call(&tools, "take", json!({ "repository": url, "model": ONE })).await;
    let all = log_text(&database).await;
    for secret in [&*ticket, &*second, &*third, url.rsplit('/').next().unwrap(), "my-secret"] {
        assert!(!all.contains(secret), "{secret} is in {all}");
    }

    // `reports` only reads.
    let count = logged(&database, CallFind::default()).await.len();
    call(&tools, "reports", json!({ "repository": SHOP })).await;
    assert_eq!(logged(&database, CallFind::default()).await.len(), count);

    // The filters. The sums are always of all the calls.
    let failed =
        CallFind { show: Some(Show::Failed), tool: Some("done".to_owned()), ..CallFind::default() };
    assert_eq!(logged(&database, failed).await.len(), 2);
    let model =
        CallFind { model: Some("opencode".to_owned()), page: Some(1), ..CallFind::default() };
    let found = calls(&database, &model).await.unwrap();
    let all: i64 = found.sums.iter().map(|sum| sum.count).sum();
    assert_eq!((found.rows.len(), all), (1, i64::try_from(count).unwrap()));
    let after = CallFind { page: Some(2), ..CallFind::default() };
    assert!(logged(&database, after).await.is_empty());

    // A log that does not work stops nothing.
    sqlx::query("DROP TABLE calls").execute(&database).await.unwrap();
    assert!(call(&tools, "take", take).await.text.starts_with("Ticket: "));
}

#[sqlx::test]
async fn an_ai_reads_the_reports_of_one_package_at_a_time(database: PgPool) {
    tables(&database).await;
    let of = |rule: &str| ["few", "many", "none", "waits"].map(|package| check(rule, package, "1"));
    push(&database, SHOP, "c1", &[of("no-panic"), of("a-goal")].concat()).await.unwrap();
    let add = async |package: &str, rule: &str, count: i32, size: i32, is_right: bool| {
        let sql = "INSERT INTO reports (repository, rule, package, file, code, sentence, fact, state, why, reviewed_at)
            SELECT $1, $2, $3, concat(at % 7, '.rs'), 'x', 'y', repeat('z', $5), CASE WHEN $6 THEN 'right' ELSE 'initial' END,
                CASE WHEN $6 THEN 'w' END, CASE WHEN $6 THEN now() END
              FROM generate_series(1, $4) AS at";
        let added = sqlx::query(sql).bind(SHOP).bind(rule).bind(package);
        added.bind(count).bind(size).bind(is_right).execute(&database).await.unwrap();
    };
    add("few", "no-panic", 1, 10, true).await;
    add("many", "no-panic", 2, 10, true).await;
    add("many", "a-goal", 58, 1000, true).await;
    add("many", "a-goal", 2, 10, false).await;
    add("waits", "a-goal", 1, 10, false).await;
    for (package, level, from, count) in
        [("few", "user", 0, 1), ("many", "conflict", 0, 3), ("many", "later", 3, 2)]
    {
        let sql = "UPDATE reports SET level = $2 WHERE id IN (
            SELECT id FROM reports WHERE package = $1 AND state = 'right' ORDER BY id OFFSET $3 LIMIT $4)";
        let set = sqlx::query(sql).bind(package).bind(level).bind(from).bind(count);
        set.execute(&database).await.unwrap();
    }
    let tools = Tools::new(Arc::new(config()), database.clone());
    let ask = async |input: Value| {
        let said = call(&tools, "reports", input).await;
        (said.ending, said.text)
    };

    let (_, overview) = ask(json!({ "repository": SHOP })).await;
    assert_eq!(
        overview,
        format!(
            "acme/shop: 61 checked reports are open, in 2 packages. 3 reports wait for a review.\n\
             The most important ones are first. Their levels: {LEVELS}\n\n\
             few: 1 open: user 1 (no-panic 1)\n\
             many: 60 open: conflict 3, later 2, not known yet 55 (a-goal 58, no-panic 2), 2 wait for a review\n\n\
             To read the reports of one package, call reports again with its name in `package`, such as `few`."
        )
    );

    // Each report is in one part, in the order of the level, the rule, the file and the number.
    let list = |text: &str| -> Vec<Value> {
        serde_json::from_str(text.split_once('\n').unwrap().1).unwrap()
    };
    let (_, first) = ask(json!({ "repository": SHOP, "package": "many" })).await;
    let (_, second) = ask(json!({ "repository": SHOP, "package": "many", "page": 2 })).await;
    assert!(first.starts_with("many: 60 checked reports are open, and 2 reports wait for a review. This is part 1 of 2, with "));
    assert!(first.contains("with the same `package` and with `page` 2.") && first.len() < 41_000);
    assert!(second.contains("No part comes after this one."), "{second}");
    let ids = |reports: &[Value]| -> Vec<i64> {
        reports.iter().map(|report| report["id"].as_i64().unwrap()).collect()
    };
    let given = [list(&first), list(&second)].concat();
    let levels: Vec<_> = given.iter().map(|report| report["level"].as_str()).collect();
    assert_eq!(levels[..5], [[Some("conflict"); 3].as_slice(), &[Some("later"); 2]].concat());
    assert!(levels[5..].iter().all(Option::is_none), "{levels:?}");
    let sql = "SELECT id FROM reports WHERE package = 'many' AND state = 'right'
                 ORDER BY level = 'conflict' DESC NULLS LAST, rule, file, id";
    let all: Vec<i64> = sqlx::query_scalar(sql).fetch_all(&database).await.unwrap();
    assert_eq!(ids(&given), all);
    let fields: Vec<_> = given[0].as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(fields.len(), 8, "{fields:?}");

    // A report is never cut.
    add("few", "a-goal", 1, 50_000, true).await;
    let (_, large) = ask(json!({ "repository": SHOP, "package": "few", "page": 2 })).await;
    assert!(large.contains("This is part 2 of 2, with 1 reports."));
    assert_eq!(list(&large)[0]["fact"].as_str().unwrap().len(), 50_000);
    let (_, first) = ask(json!({ "repository": SHOP, "package": "few" })).await;
    assert_eq!((list(&first).len(), &list(&first)[0]["level"]), (1, &json!("user")));

    for (input, ending, says) in [
        (
            json!({ "repository": SHOP, "package": "many", "page": 3 }),
            Ending::Refused,
            "There is no part 3",
        ),
        (
            json!({ "repository": SHOP, "package": "many", "page": 0 }),
            Ending::Refused,
            "the first one is 1",
        ),
        (json!({ "repository": SHOP, "page": 1 }), Ending::Refused, "there are no parts"),
        (json!({ "repository": SHOP, "package": "mnay" }), Ending::Refused, "has no package mnay"),
        (
            json!({ "repository": "acme/shpo" }),
            Ending::Refused,
            "no checks of the repository acme/shpo",
        ),
        (
            json!({ "repository": SHOP, "package": "none" }),
            Ending::Ok,
            "No checked report of the package none is open. 0 reports",
        ),
        (
            json!({ "repository": SHOP, "package": "waits" }),
            Ending::Ok,
            "package waits is open. 1 reports",
        ),
    ] {
        let said = ask(input).await;
        assert!(said.0 == ending && said.1.contains(says), "{said:?}");
    }
    sqlx::query("DELETE FROM reports WHERE state = 'right'").execute(&database).await.unwrap();
    let (_, none) = ask(json!({ "repository": SHOP })).await;
    assert_eq!(none, "No checked report of acme/shop is open. 3 reports wait for a review.");
}

/// What `waiting` says to a model.
async fn waiting(tools: &Tools, model: &str) -> Value {
    call(tools, "waiting", json!({ "repository": SHOP, "model": model })).await.data.unwrap()
}

#[sqlx::test]
async fn a_program_sees_how_many_tasks_take_can_give(database: PgPool) {
    tables(&database).await;
    let tools = Tools::new(Arc::new(config()), database.clone());
    let numbers = |list: &[(&str, usize)]| {
        let one = |(kind, tasks): &(&str, usize)| json!({ "kind": kind, "tasks": tasks });
        json!({ "kinds": list.iter().map(one).collect::<Vec<_>>() })
    };
    let refused = call(&tools, "waiting", json!({ "repository": SHOP, "model": ONE })).await;
    assert!(refused.ending == Ending::Refused && refused.data.is_none(), "{}", refused.text);
    let checks = [check("no-panic", "crates/list", "1"), check("no-panic", "crates/text", "1")];
    push(&database, SHOP, "c1", &checks).await.unwrap();
    let input = json!({ "repository": SHOP, "model": "gpt-9" });
    let refused = call(&tools, "waiting", input).await;
    assert!(refused.text.contains("gpt-9 is not registered"), "{}", refused.text);

    // The name can have the form of a provider.
    let name = format!("deepseek/{ONE}:floor");
    assert_eq!(waiting(&tools, &name).await, numbers(&[("suspect", 2), ("review", 0)]));
    assert_eq!(waiting(&tools, THREE).await, numbers(&[("hint", 2)]));

    // A person paused the queue.
    let db = &mut *database.acquire().await.unwrap();
    job_queue::pause_queue(db, SHOP).await.unwrap();
    assert_eq!(waiting(&tools, ONE).await, numbers(&[("suspect", 0), ("review", 0)]));
    assert_eq!(waiting(&tools, THREE).await, numbers(&[("hint", 0)]));
    assert!(look(&database, ONE).await.is_none());
    job_queue::resume_queue(db, SHOP).await.unwrap();

    // A task that someone has does not count, and one that comes back does.
    let first = look(&database, ONE).await.unwrap();
    assert_eq!(waiting(&tools, ONE).await, numbers(&[("suspect", 1), ("review", 0)]));
    let second = look(&database, ONE).await.unwrap();
    assert_eq!(waiting(&tools, ONE).await, numbers(&[("suspect", 0), ("review", 0)]));
    assert!(look(&database, ONE).await.is_none());
    answer(&database, &first, found(vec![place("a.rs")])).await.unwrap();
    assert_eq!(waiting(&tools, FOUR).await, numbers(&[("review", 1)]));

    // After three failures, this model does not get it again.
    fail(&database, &second.ticket, "no disk").await.unwrap().unwrap();
    for _ in 0..2 {
        assert_eq!(waiting(&tools, ONE).await, numbers(&[("suspect", 1), ("review", 1)]));
        let again = look(&database, ONE).await.unwrap();
        fail(&database, &again.ticket, "no disk").await.unwrap().unwrap();
    }
    assert_eq!(waiting(&tools, ONE).await, numbers(&[("suspect", 0), ("review", 1)]));
    assert!(look(&database, ONE).await.is_none());

    // The second review is for another model, and a strong one decides when the two do not agree.
    let review = next(&database, Some(Kind::Review)).await.unwrap();
    answer(&database, &review, Answer::Outcomes(vec![right()])).await.unwrap();
    assert_eq!(waiting(&tools, ONE).await, numbers(&[("suspect", 0), ("review", 0)]));
    assert!(next(&database, Some(Kind::Review)).await.is_none());
    assert_eq!(waiting(&tools, FOUR).await, numbers(&[("review", 1)]));
    assert_eq!(waiting(&tools, TWO).await, numbers(&[("decide", 0)]));
    let review = self::second(&database).await.unwrap();
    answer(&database, &review, Answer::Outcomes(vec![wrong()])).await.unwrap();
    assert_eq!(waiting(&tools, TWO).await, numbers(&[("decide", 1)]));

    // It changes nothing, so it is not in the log.
    assert!(logged(&database, CallFind::default()).await.is_empty());
}

#[sqlx::test]
async fn a_large_answer_is_cut_in_the_log(database: PgPool) {
    tables(&database).await;
    let tools = Tools::new(Arc::new(config()), database.clone());
    let answer = found(vec![Place { fact: "é".repeat(30_000), ..place("a.rs") }]);
    call(&tools, "done", json!({ "ticket": "old", "answer": answer })).await;
    let rows = logged(&database, CallFind::default()).await;
    let text = rows[0].input.as_str().unwrap();
    assert!(text.len() < 20_010 && text.ends_with("é…"), "{}", text.len());
}

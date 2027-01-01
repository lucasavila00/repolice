//! Stories of the tasks, each in a new database.

use std::slice::from_ref;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use repolice_core::{Check, Checks};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt as _;

use crate::checks::{
    self, Answer, Found, Kind, Outcome, Place, Taken, checked, done, fail, left, model_name,
    release, repositories, take,
};
use crate::config::{Config, Origin};
use crate::mcp::{no_task, told};
use crate::push::{self, Key};
use crate::reports::{self, Find, Verdict};
use crate::sealed::{Use, seal_value};
use crate::server::{Server, router};
use crate::web_app::WebApp;

const SHOP: &str = "acme/shop";
const ANA: &str = "ana@example.com";
/// Three models. The first one did all the looks before the table `checks`.
const ONE: &str = "deepseek-v4.1-flash-1214";
const TWO: &str = "kimi-k3";
const THREE: &str = "glm-5";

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

fn found(places: Vec<Place>) -> Answer {
    let (summary, opinion) = ("A list library.".to_owned(), "`first` is the weakest.".to_owned());
    Answer::Found(Found { summary, opinion, places })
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
    Outcome::Right("`render` calls it with an empty list.".to_owned())
}

fn wrong() -> Outcome {
    Outcome::Wrong("The list has an item.".to_owned())
}

fn files(task: &Taken) -> Vec<&str> {
    task.reports.iter().map(|report| &*report.file).collect()
}

async fn push(
    database: &PgPool,
    repository: &str,
    commit: &str,
    checks: &[Check],
) -> Result<u64, crate::answer::Failure> {
    let checks = Checks { commit: commit.to_owned(), checks: checks.to_vec() };
    checks::push(database, repository, &checks).await
}

fn config() -> Config {
    Config {
        web_app: "unused".into(),
        app_url: Origin::read("https://app.test").unwrap(),
        oidc_issuer_url: "https://issuer.test".to_owned(),
        oidc_client_id: "repolice".to_owned(),
        client_secret: "secret".to_owned(),
        token_signing_secret: "a secret of 32 characters or more".to_owned(),
    }
}

/// A web app with no files: a page is only its JSON.
fn web_app() -> WebApp {
    let mut web_app = WebApp::default();
    "<!--page-->".clone_into(&mut web_app.document);
    web_app
}

async fn next(database: &PgPool, kind: Option<Kind>) -> Option<Taken> {
    take(database, SHOP, kind, ONE, ANA).await.unwrap()
}

/// The next look of a model.
async fn look(database: &PgPool, model: &str) -> Option<Taken> {
    take(database, SHOP, Some(Kind::Suspect), model, ANA).await.unwrap()
}

/// The two looks that a check needs: each model finds these places.
async fn looks(database: &PgPool, places: Vec<Place>) {
    for model in [ONE, TWO] {
        let task = look(database, model).await.unwrap();
        assert_eq!(answer(database, &task, found(places.clone())).await.unwrap(), "Saved.");
    }
}

/// The checks that need a look.
async fn need(database: &PgPool) -> i64 {
    repositories(database).await.unwrap().iter().map(|(_, need)| need).sum()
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
    assert!(ended.line.starts_with("DONE task "), "{}", ended.line);
    assert!(
        ended.line.ends_with(
            ": suspect no-panic crates/list, 0 places. Queue: suspect 2 checks need a look, this model can look at 1 checks, 0 run; review 0 wait, 0 run; decide 0 wait, 0 run."
        ),
        "{}",
        ended.line
    );
}

#[sqlx::test]
async fn a_place_becomes_a_checked_report(database: PgPool) {
    tables(&database).await;
    let checks = [check("no-panic", "crates/list", "1"), check("no-panic", "crates/text", "1")];
    assert_eq!(push(&database, SHOP, "c1", &checks).await.unwrap(), 2);
    // The same checks at another commit need no new look.
    assert_eq!(push(&database, SHOP, "c2", &checks).await.unwrap(), 0);
    assert!(take(&database, "acme/other", None, ONE, ANA).await.unwrap().is_none());

    let (list, text) = (next(&database, None).await.unwrap(), next(&database, None).await.unwrap());
    assert_eq!(
        (&*list.task.check.package, &*text.task.check.package, &*list.task.commit),
        ("crates/list", "crates/text", "c2")
    );
    assert!(next(&database, None).await.is_none());

    // A wrong form saves nothing.
    let wrong_kind = answer(&database, &list, Answer::Outcomes(vec![])).await;
    assert_eq!(wrong_kind.unwrap_err(), "A suspect task needs `found`.");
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

    // One model is not enough, and it has no more to do.
    assert!(next(&database, None).await.is_none());
    for places in [vec![place("a.rs")], vec![]] {
        let task = look(&database, TWO).await.unwrap();
        answer(&database, &task, found(places)).await.unwrap();
    }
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
    let sums = reports::sums(&database, None, None).await.unwrap();
    assert_eq!(sums.iter().map(|sum| sum.count).collect::<Vec<_>>(), [1, 1]);
    assert_eq!(sums[0].sentence, "A function never panics");
    let sentence = some(&sums[0].sentence);
    assert_eq!(seen(Find { sentence, page: Some(1), ..wrong }).await, ["b.rs"]);
}

/// Two reviews that say the same.
async fn agree(database: &PgPool, first: &Taken, outcomes: Vec<Outcome>) {
    answer(database, first, Answer::Outcomes(outcomes.clone())).await.unwrap();
    let second = next(database, Some(Kind::Review)).await.unwrap();
    assert_eq!(files(&second), files(first));
    answer(database, &second, Answer::Outcomes(outcomes)).await.unwrap();
}

#[sqlx::test]
async fn a_strong_model_decides_only_what_two_reviews_do_not_agree_on(database: PgPool) {
    tables(&database).await;
    push(&database, SHOP, "c", &[check("no-panic", "crates/list", "1")]).await.unwrap();
    looks(&database, vec![place("a.rs"), place("b.rs"), place("c.rs")]).await;

    let first = next(&database, None).await.unwrap();
    let outcomes = Answer::Outcomes(vec![right(), right(), wrong()]);
    answer(&database, &first, outcomes).await.unwrap();
    // One review is not enough.
    assert_eq!(checked(&database, SHOP, None).await.unwrap().1, 3);
    let second = next(&database, None).await.unwrap();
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
        [[Outcome::Right(_)], [Outcome::Wrong(_)]]
    ));
    answer(&database, &decide, Answer::Outcomes(vec![right()])).await.unwrap();
    let (open, waiting) = checked(&database, SHOP, None).await.unwrap();
    assert_eq!((open.len(), waiting), (2, 0));
    assert!(next(&database, None).await.is_none());
}

#[sqlx::test]
async fn only_a_new_review_closes_a_report(database: PgPool) {
    tables(&database).await;
    // The review after a check of the package with these places.
    let reviewed = async |package_hash: &str, files: &[&str]| {
        let package_hash = package_hash.to_owned();
        let check = Check { package_hash, ..check("no-panic", "crates/list", "1") };
        push(&database, SHOP, "c", &[check]).await.unwrap();
        // White space does not count.
        let code = format!("list{}[0]", " ".repeat(files.len()));
        let place = |file: &&str| Place { code: code.clone(), ..place(file) };
        looks(&database, files.iter().map(place).collect()).await;
        next(&database, None).await
    };
    let open = async || {
        let reports = checked(&database, SHOP, None).await.unwrap().0;
        reports.into_iter().map(|report| report.file).collect::<Vec<_>>()
    };
    let review = reviewed("p1", &["a.rs", "b.rs"]).await.unwrap();
    agree(&database, &review, vec![right(), wrong()]).await;

    // The wrong one does not come back: the rule is the same. The right one has a review again, also when nobody found it.
    assert_eq!(files(&reviewed("p2", &["b.rs"]).await.unwrap()), ["a.rs"]);
    // Nobody did this review. The next one takes its place.
    let review = reviewed("p3", &["c.rs"]).await.unwrap();
    assert_eq!(files(&review), ["a.rs", "c.rs"]);
    assert_eq!((&*review.reports[0].state, &*review.reports[1].state), ("right", "initial"));
    let closed = Outcome::Closed("It has a check now.".to_owned());
    agree(&database, &review, vec![closed, right()]).await;
    assert_eq!(open().await, ["c.rs"]);

    // The correction went away.
    let review = reviewed("p4", &["a.rs"]).await.unwrap();
    assert_eq!(files(&review), ["a.rs", "c.rs"]);
    agree(&database, &review, vec![right(), right()]).await;
    assert_eq!(open().await, ["a.rs", "c.rs"]);
}

#[sqlx::test]
async fn a_new_review_takes_the_place_of_one_that_waits(database: PgPool) {
    tables(&database).await;
    let list = |hash| [check("no-panic", "crates/list", hash)];
    push(&database, SHOP, "c1", &list("1")).await.unwrap();
    looks(&database, vec![place("a.rs")]).await;
    // The review waits, and the package changes. Nobody knows when two models look at the new code, so the review stays.
    push(&database, SHOP, "c2", &list("2")).await.unwrap();
    let task = look(&database, ONE).await.unwrap();
    answer(&database, &task, found(vec![place("b.rs")])).await.unwrap();
    let states = || sqlx::query_scalar("SELECT data->>'commit' FROM jobs WHERE name = 'review'");
    let waiting: Vec<String> = states().fetch_all(&database).await.unwrap();
    assert_eq!(waiting, ["c1"]);
    let task = look(&database, TWO).await.unwrap();
    answer(&database, &task, found(vec![])).await.unwrap();
    let review = next(&database, None).await.unwrap();
    assert_eq!((&*review.task.commit, files(&review)), ("c2", vec!["a.rs", "b.rs"]));
    assert!(next(&database, None).await.is_none());

    // An AI gives it back.
    fail(&database, &review.ticket, "no access").await.unwrap().unwrap();
    assert!(next(&database, Some(Kind::Review)).await.is_some());
}

#[sqlx::test]
async fn a_look_does_not_count_when_a_commit_comes_in_the_middle(database: PgPool) {
    tables(&database).await;
    push(&database, SHOP, "c1", &[check("no-panic", "crates/list", "1")]).await.unwrap();
    let old = look(&database, ONE).await.unwrap();
    let new = Check { package_hash: "p2".to_owned(), ..check("no-panic", "crates/list", "1") };
    assert_eq!(push(&database, SHOP, "c2", &[new]).await.unwrap(), 1);
    let said = answer(&database, &old, found(vec![place("b.rs")])).await.unwrap();
    assert!(said.contains("your look does not count"), "{said}");
    assert_eq!(need(&database).await, 1);

    // The same model looks again, at what changed after the commit that it read.
    let again = look(&database, ONE).await.unwrap();
    assert_eq!((&*again.task.commit, again.task.base.as_deref()), ("c2", Some("c1")));
    answer(&database, &again, found(vec![place("a.rs")])).await.unwrap();
    assert!(next(&database, None).await.is_none());
    let other = look(&database, TWO).await.unwrap();
    answer(&database, &other, found(vec![])).await.unwrap();
    // The review has the report of the old look too.
    let review = next(&database, None).await.unwrap();
    assert_eq!((&*review.task.commit, files(&review)), ("c2", vec!["b.rs", "a.rs"]));
}

#[sqlx::test]
async fn two_different_models_finish_a_check(database: PgPool) {
    tables(&database).await;
    push(&database, SHOP, "c1", &[check("no-panic", "crates/list", "1")]).await.unwrap();
    let first = look(&database, ONE).await.unwrap();
    // The same model does not get it two times, and another one does.
    assert!(next(&database, None).await.is_none());
    answer(&database, &first, found(vec![place("a.rs")])).await.unwrap();
    assert!(next(&database, None).await.is_none());
    assert_eq!(need(&database).await, 1);
    let db = &mut *database.acquire().await.unwrap();
    let of_one = no_task(Some(Kind::Suspect), ONE, &left(db, SHOP, ONE).await.unwrap());
    assert!(
        of_one.ends_with(
            "NO suspect TASK. deepseek-v4.1-flash-1214 has no more checks to look at, but 1 checks still need a look of another \
             model. Queue: suspect 1 checks need a look, this model can look at 0 checks, 0 run; review 0 wait, 0 run; decide 0 \
             wait, 0 run."
        ),
        "{of_one}"
    );

    let second = look(&database, TWO).await.unwrap();
    answer(&database, &second, found(vec![place("b.rs")])).await.unwrap();
    assert_eq!(need(&database).await, 0);
    let of_two = no_task(Some(Kind::Suspect), TWO, &left(db, SHOP, TWO).await.unwrap());
    assert!(of_two.contains("NO suspect TASK. Queue: suspect 0 checks need a look"), "{of_two}");
    let review = next(&database, None).await.unwrap();
    assert_eq!((review.kind, files(&review)), (Kind::Review, vec!["a.rs", "b.rs"]));
    assert_eq!(review.task.model.as_deref(), Some(ONE));

    // A model that comes late: only its new places have a review, and the other review stays.
    let late = look(&database, THREE).await.unwrap();
    answer(&database, &late, found(vec![place("a.rs"), place("c.rs")])).await.unwrap();
    let of_late = next(&database, None).await.unwrap();
    assert_eq!((of_late.kind, files(&of_late)), (Kind::Review, vec!["c.rs"]));
    agree(&database, &review, vec![right(), right()]).await;
    agree(&database, &of_late, vec![right()]).await;
    assert_eq!(checked(&database, SHOP, None).await.unwrap().0.len(), 3);
    assert!(look(&database, THREE).await.is_none());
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
    looks(&database, vec![]).await;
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
    let (one, two) = (look(&database, TWO).await.unwrap(), look(&database, TWO).await.unwrap());
    assert_eq!((package(&one), package(&two)), ("a".to_owned(), "b".to_owned()));
    fail(&database, &one.ticket, "no access").await.unwrap().unwrap();
    answer(&database, &two, found(vec![])).await.unwrap();
    // The other one comes first, also with more looks.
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
    for _ in 0..3 {
        let line = left(db, SHOP, ONE).await.unwrap().line;
        assert!(line.contains("this model can look at 1 checks"), "{line}");
        let task = look(&database, ONE).await.unwrap();
        fail(&database, &task.ticket, "no access").await.unwrap().unwrap();
    }
    assert!(look(&database, ONE).await.is_none());
    let line = left(db, SHOP, ONE).await.unwrap().line;
    assert!(line.contains("1 checks need a look, this model can look at 0 checks"), "{line}");
    assert!(look(&database, TWO).await.is_some());

    push(&database, SHOP, "c2", &[check("no-panic", "crates/list", "2")]).await.unwrap();
    assert!(look(&database, ONE).await.is_some());
}

#[sqlx::test]
async fn agents_at_the_same_time_look_at_different_checks(database: PgPool) {
    tables(&database).await;
    let checks = ["a", "b", "c", "d", "e"].map(|package| check("no-panic", package, "1"));
    push(&database, SHOP, "c1", &checks).await.unwrap();
    let ask = async |models: &[&'static str]| {
        let asks = models.iter().map(|model| {
            let (database, model) = (database.clone(), *model);
            tokio::spawn(async move { look(&database, model).await })
        });
        let mut packages = Vec::new();
        for ask in asks.collect::<Vec<_>>() {
            packages.extend(ask.await.unwrap().map(|taken| taken.task.check.package));
        }
        packages.sort();
        packages
    };
    // Two models, and each check has one look.
    assert_eq!(ask(&[ONE, TWO, ONE, TWO]).await.len(), 4);
    let counts = "SELECT count(DISTINCT data->>'package') FROM jobs";
    let different: i64 = sqlx::query_scalar(counts).fetch_one(&database).await.unwrap();
    assert_eq!(different, 4);
    // One model never gets the same check two times.
    assert_eq!(ask(&[THREE; 8]).await, ["a", "b", "c", "d", "e"]);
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
    let old = look(&database, THREE).await.unwrap();
    push(&database, SHOP, "c2", &list("2")).await.unwrap();
    looks(&database, vec![place("a.rs")]).await;
    answer(&database, &old, found(vec![place("a.rs"), place("b.rs")])).await.unwrap();

    // The review of the newer looks stays. The other one has only the new report, on the new code.
    let (one, two) = (next(&database, None).await.unwrap(), next(&database, None).await.unwrap());
    assert_eq!((&*one.task.commit, files(&one)), ("c2", vec!["a.rs"]));
    assert_eq!((&*two.task.commit, files(&two)), ("c2", vec!["b.rs"]));
    agree(&database, &one, vec![right()]).await;
    agree(&database, &two, vec![right()]).await;
    assert_eq!(checked(&database, SHOP, None).await.unwrap().0.len(), 2);
}

/// The task of the second review of three places: the first one says right, right and wrong.
async fn second_review(database: &PgPool) -> Taken {
    push(database, SHOP, "c1", &[check("no-panic", "crates/list", "1")]).await.unwrap();
    looks(database, vec![place("a.rs"), place("b.rs"), place("c.rs")]).await;
    let first = next(database, None).await.unwrap();
    answer(database, &first, Answer::Outcomes(vec![right(), right(), wrong()])).await.unwrap();
    next(database, None).await.unwrap()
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

    // The text of the rule changed, so the wrong report comes back when only one of the two models finds it again.
    for places in [vec![place("c.rs")], vec![]] {
        let model = if places.is_empty() { TWO } else { ONE };
        let task = look(&database, model).await.unwrap();
        answer(&database, &task, found(places)).await.unwrap();
    }
    let first = next(&database, None).await.unwrap();
    assert_eq!(files(&first), ["a.rs", "b.rs", "c.rs"]);

    // Now a newer review has the report of the strong model.
    let said = answer(&database, &decide, Answer::Outcomes(vec![right()])).await.unwrap();
    assert!(said.contains("a newer review has the same reports"), "{said}");
    assert_eq!(checked(&database, SHOP, None).await.unwrap().1, 1);
}

#[sqlx::test]
async fn an_old_review_does_not_change_a_newer_verdict(database: PgPool) {
    tables(&database).await;
    let second = second_review(&database).await;
    push(&database, SHOP, "c2", &[check("no-panic", "crates/list", "2")]).await.unwrap();
    looks(&database, vec![]).await;
    let review = next(&database, None).await.unwrap();
    agree(&database, &review, vec![Outcome::Closed("It is gone.".to_owned()); 3]).await;
    answer(&database, &second, Answer::Outcomes(vec![right(), right(), wrong()])).await.unwrap();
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
        looks(&database, vec![place("a.rs")]).await;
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
        looks(&database, vec![place("a.rs")]).await;
    }
    let mut reviews = Vec::new();
    while let Some(review) = next(&database, None).await {
        reviews.push(review);
    }
    // Nobody ends the review of the other rule.
    reviews.retain(|review| review.task.check.rule == "no-panic");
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

    push(&database, SHOP, "c3", &[list]).await.unwrap();
    assert_eq!(open().await, (vec!["crates/list".to_owned()], 0));
    let closed = Find { verdict: Some(Verdict::Closed), ..Find::default() };
    assert_eq!(reports::list(&database, &closed).await.unwrap().rows.len(), 2);
    // Nobody looks at their checks.
    assert_eq!(look(&database, THREE).await.unwrap().task.check.package, "crates/list");
    assert!(look(&database, THREE).await.is_none());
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
    assert!(!told(SHOP, &first).unwrap().contains("git diff"));
    answer(&database, &first, found(vec![place("a.rs")])).await.unwrap();

    let second = suspect("c2", "r1").await;
    let text = told(SHOP, &second).unwrap();
    assert!(text.contains("Difference: git diff c1 c2 -- crates/list\n"), "{text}");
    assert!(text.contains(r#""file": "a.rs""#), "{text}");
    // The other model never looked at this package.
    let other = look(&database, TWO).await.unwrap();
    assert_eq!(other.task.base, None);
    answer(&database, &other, found(vec![])).await.unwrap();
    // A task that failed checked nothing.
    fail(&database, &second.ticket, "no access").await.unwrap().unwrap();
    let third = suspect("c3", "r1").await;
    assert_eq!(third.task.base.as_deref(), Some("c1"));
    assert_eq!(look(&database, TWO).await.unwrap().task.base.as_deref(), Some("c2"));

    // The answer of the third one comes after that of the fourth one, and the fourth one is still the newest.
    let fourth = suspect("c4", "r1").await;
    assert_eq!(fourth.task.base.as_deref(), Some("c1"));
    answer(&database, &fourth, found(vec![])).await.unwrap();
    answer(&database, &third, found(vec![])).await.unwrap();
    assert_eq!(suspect("c5", "r1").await.task.base.as_deref(), Some("c4"));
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
    looks(&database, vec![]).await;
    hours_pass().await;
    assert_eq!(pushed("c1").await, 0);

    // Two models look at the change first.
    pushed("c2").await;
    let change = look(&database, ONE).await.unwrap();
    answer(&database, &change, found(vec![])).await.unwrap();
    hours_pass().await;
    assert_eq!(pushed("c2").await, 0);
    let change = look(&database, TWO).await.unwrap();
    answer(&database, &change, found(vec![])).await.unwrap();
    assert_eq!(pushed("c2").await, 1);
    assert_eq!(pushed("c2").await, 0);

    // A change before the full check starts takes its place, and the hours start again.
    assert_eq!(pushed("c3").await, 1);
    for model in [ONE, TWO] {
        let change = look(&database, model).await.unwrap();
        assert_eq!(change.task.base.as_deref(), Some("c2"));
        answer(&database, &change, found(vec![place("a.rs")])).await.unwrap();
    }
    let review = next(&database, None).await.unwrap();
    agree(&database, &review, vec![right()]).await;
    assert_eq!(pushed("c3").await, 0);
    hours_pass().await;
    assert_eq!(pushed("c3").await, 1);

    // It is behind a new check of another package.
    let checks = [list("c3"), check("no-panic", "crates/text", "1")];
    assert_eq!(push(&database, SHOP, "c3", &checks).await.unwrap(), 1);
    for model in [ONE, TWO] {
        let text = look(&database, model).await.unwrap();
        assert_eq!(text.task.check.package, "crates/text");
        answer(&database, &text, found(vec![])).await.unwrap();
        let full = look(&database, model).await.unwrap();
        assert_eq!((&*full.task.check.package, full.task.base), ("crates/list", None));
        let places = found(vec![place("a.rs"), place("b.rs")]);
        done(&database, &full.ticket, &places).await.unwrap().unwrap();
    }
    // Its review is a new one, also with the same hashes.
    let review = next(&database, None).await.unwrap();
    assert_eq!(files(&review), ["a.rs", "b.rs"]);
    agree(&database, &review, vec![right(), right()]).await;
    hours_pass().await;
    assert_eq!(push(&database, SHOP, "c3", &checks).await.unwrap(), 0);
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

    let sql = "SELECT package, commit, looked_by, had_difference, is_full, changed_at < now() - INTERVAL '1 hour' FROM checks ORDER BY 1";
    let checks: Vec<(String, String, Vec<String>, bool, bool, bool)> =
        sqlx::query_as(sql).fetch_all(&database).await.unwrap();
    let row = |package: &str, commit: &str, is_done: bool, had_difference, is_full| {
        let looked_by = if is_done { vec![ONE.to_owned()] } else { vec![] };
        (package.to_owned(), commit.to_owned(), looked_by, had_difference, is_full, true)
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
    // The second model ends the check. The closed report of the review that waited is in the new one.
    let mut other = look(&database, TWO).await.unwrap();
    while other.task.check.package != "changed" {
        other = look(&database, TWO).await.unwrap();
    }
    answer(&database, &other, found(vec![])).await.unwrap();
    let review = next(&database, Some(Kind::Review)).await.unwrap();
    assert_eq!(
        (review.task.reports.clone(), next(&database, Some(Kind::Review)).await.is_none()),
        (vec![report], true)
    );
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
    for path in ["/", "/overview", "/queue", "/jobs/1", "/reports", "/reports/1", "/connect"] {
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

    let path = url.strip_prefix("https://app.test").unwrap();
    let added = send(path).await;
    assert_eq!(added, (StatusCode::OK, "acme/shop: 1 of 1 checks need new looks.\n".to_owned()));
    assert_eq!(next(&database, None).await.unwrap().task.check.package, "crates/list");
}

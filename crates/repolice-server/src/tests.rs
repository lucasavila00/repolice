//! Stories of the tasks, each in a new database.

use std::slice::from_ref;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use repolice_core::{Check, Checks};
use sqlx::PgPool;
use tower::ServiceExt as _;

use crate::checks::{self, Answer, Found, Kind, Outcome, Place, Taken, checked, done, fail, take};
use crate::config::{Config, Origin};
use crate::mcp::told;
use crate::push::{self, Key};
use crate::reports::{self, Find, Verdict};
use crate::sealed::{Use, seal_value};
use crate::server::{Server, router};
use crate::web_app::WebApp;

const SHOP: &str = "acme/shop";
const ANA: &str = "ana@example.com";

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
    take(database, SHOP, kind, ANA).await.unwrap()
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
            ": suspect no-panic crates/list, 0 places. Queue: suspect 1 wait, 0 run; review 0 wait, 0 run; decide 0 wait, 0 run."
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
    // The same checks at another commit are not new.
    assert_eq!(push(&database, SHOP, "c2", &checks).await.unwrap(), 0);
    assert!(take(&database, "acme/other", None, ANA).await.unwrap().is_none());

    let (list, text) = (next(&database, None).await.unwrap(), next(&database, None).await.unwrap());
    assert_eq!(
        (&*list.task.check.package, &*text.task.check.package, &*list.task.commit),
        ("crates/list", "crates/text", "c1")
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
    let suspect = next(&database, None).await.unwrap();
    let places = vec![place("a.rs"), place("b.rs"), place("c.rs")];
    answer(&database, &suspect, found(places)).await.unwrap();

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
        let task = next(&database, Some(Kind::Suspect)).await.unwrap();
        // White space does not count.
        let code = format!("list{}[0]", " ".repeat(files.len()));
        let place = |file: &&str| Place { code: code.clone(), ..place(file) };
        let places = files.iter().map(place).collect();
        answer(&database, &task, found(places)).await.unwrap();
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
async fn a_new_check_takes_the_place_of_an_old_one(database: PgPool) {
    tables(&database).await;
    let checks =
        |hash| [check("no-panic", "crates/list", hash), check("no-copy", "crates/list", "1")];
    push(&database, SHOP, "c1", &checks("1")).await.unwrap();
    assert_eq!(push(&database, SHOP, "c2", &checks("2")).await.unwrap(), 1);
    // It keeps the place before the task that came after the old one.
    let panic = next(&database, None).await.unwrap();
    assert_eq!((&*panic.task.check.rule, &*panic.task.commit), ("no-panic", "c2"));
    let copy = next(&database, None).await.unwrap();
    assert_eq!((&*copy.task.check.rule, &*copy.task.commit), ("no-copy", "c1"));
    answer(&database, &panic, found(vec![place("a.rs")])).await.unwrap();

    // The review waits until the next check has its answer.
    push(&database, SHOP, "c3", &checks("3")).await.unwrap();
    let task = next(&database, Some(Kind::Suspect)).await.unwrap();
    answer(&database, &task, found(vec![place("b.rs")])).await.unwrap();
    let review = next(&database, None).await.unwrap();
    assert_eq!((&*review.task.commit, files(&review)), ("c3", vec!["a.rs", "b.rs"]));
    assert!(next(&database, None).await.is_none());

    // An AI gives it back.
    fail(&database, &review.ticket, "no access").await.unwrap().unwrap();
    assert!(next(&database, Some(Kind::Review)).await.is_some());
}

#[sqlx::test]
async fn an_old_task_goes_away(database: PgPool) {
    tables(&database).await;
    let list = |hash| check("no-panic", "crates/list", hash);
    let places = || found(vec![place("a.rs")]);
    push(&database, SHOP, "c1", &[list("1"), check("no-panic", "crates/text", "1")]).await.unwrap();
    let task = next(&database, None).await.unwrap();
    answer(&database, &task, places()).await.unwrap();

    // Its review waits, and the package changes. Another package is not there now.
    push(&database, SHOP, "c2", &[list("2")]).await.unwrap();
    let old = next(&database, None).await.unwrap();
    assert_eq!((old.kind, &*old.task.commit), (Kind::Suspect, "c2"));
    assert!(next(&database, None).await.is_none());

    // The package changes while an AI has the task.
    push(&database, SHOP, "c3", &[list("3")]).await.unwrap();
    let said = answer(&database, &old, found(vec![place("b.rs")])).await.unwrap();
    assert!(said.contains("a newer task does the check again"), "{said}");
    let new = next(&database, None).await.unwrap();
    assert_eq!((new.kind, &*new.task.commit), (Kind::Suspect, "c3"));
    assert!(next(&database, None).await.is_none());
    assert_eq!(answer(&database, &new, places()).await.unwrap(), "Saved.");
    // The review of the new task has the report of the old answer too.
    let review = next(&database, None).await.unwrap();
    assert_eq!((&*review.task.commit, files(&review)), ("c3", vec!["a.rs", "b.rs"]));
}

#[sqlx::test]
async fn a_package_that_changes_at_each_commit_has_one_task_that_waits(database: PgPool) {
    tables(&database).await;
    let list = |hash: u32| [check("no-panic", "crates/list", &hash.to_string())];
    push(&database, SHOP, "c0", &list(0)).await.unwrap();
    let old = next(&database, None).await.unwrap();
    for hash in 1..=10 {
        assert_eq!(push(&database, SHOP, &format!("c{hash}"), &list(hash)).await.unwrap(), 1);
    }
    let new = next(&database, None).await.unwrap();
    assert_eq!(&*new.task.commit, "c10");
    assert!(next(&database, None).await.is_none());

    // The older one waits again, and the newer one has its end. A new check must not get the lower number: it would be old.
    fail(&database, &old.ticket, "no access").await.unwrap().unwrap();
    answer(&database, &new, found(vec![])).await.unwrap();
    push(&database, SHOP, "c11", &list(11)).await.unwrap();
    let last = next(&database, None).await.unwrap();
    assert_eq!(&*last.task.commit, "c11");
    assert_eq!(answer(&database, &last, found(vec![])).await.unwrap(), "Saved.");
    assert!(next(&database, None).await.is_none());
}

#[sqlx::test]
async fn an_old_answer_after_the_newer_one_has_a_review_of_its_own(database: PgPool) {
    tables(&database).await;
    let list = |hash| [check("no-panic", "crates/list", hash)];
    push(&database, SHOP, "c1", &list("1")).await.unwrap();
    let old = next(&database, None).await.unwrap();
    push(&database, SHOP, "c2", &list("2")).await.unwrap();
    let new = next(&database, None).await.unwrap();
    answer(&database, &new, found(vec![place("a.rs")])).await.unwrap();
    answer(&database, &old, found(vec![place("a.rs"), place("b.rs")])).await.unwrap();

    // The review of the newer task stays. The other one has only the new report, on the new code.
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
    let suspect = next(database, None).await.unwrap();
    let places = vec![place("a.rs"), place("b.rs"), place("c.rs")];
    answer(database, &suspect, found(places)).await.unwrap();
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
    let said = answer(&database, &second, outcomes).await.unwrap();
    assert!(said.contains("a newer task does the check again"), "{said}");
    let (open, waiting) = checked(&database, SHOP, None).await.unwrap();
    assert_eq!((open.len(), &*open[0].file, waiting), (1, "a.rs", 1));

    // No strong model decides on the old code: the only task is the new check. The text of the rule changed, so the wrong report
    // comes back when it is found again.
    let suspect = next(&database, None).await.unwrap();
    assert_eq!((suspect.kind, &*suspect.task.commit), (Kind::Suspect, "c2"));
    assert!(next(&database, None).await.is_none());
    answer(&database, &suspect, found(vec![place("c.rs")])).await.unwrap();
    let first = next(&database, None).await.unwrap();
    assert_eq!(files(&first), ["a.rs", "b.rs", "c.rs"]);

    // An old first review adds no second one.
    push(&database, SHOP, "c3", &[check("no-panic", "crates/list", "3")]).await.unwrap();
    answer(&database, &first, Answer::Outcomes(vec![right(), right(), right()])).await.unwrap();
    assert!(next(&database, Some(Kind::Review)).await.is_none());
}

#[sqlx::test]
async fn an_old_review_does_not_change_a_newer_verdict(database: PgPool) {
    tables(&database).await;
    let second = second_review(&database).await;
    push(&database, SHOP, "c2", &[check("no-panic", "crates/list", "2")]).await.unwrap();
    let suspect = next(&database, None).await.unwrap();
    answer(&database, &suspect, found(vec![])).await.unwrap();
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
        let task = next(&database, Some(Kind::Suspect)).await.unwrap();
        answer(&database, &task, found(vec![place("a.rs")])).await.unwrap();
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
        let task = next(&database, Some(Kind::Suspect)).await.unwrap();
        answer(&database, &task, found(vec![place("a.rs")])).await.unwrap();
    }
    let of_list = next(&database, None).await.unwrap();
    let of_text = next(&database, None).await.unwrap();
    // Nobody ends the review of the third one.
    next(&database, None).await.unwrap();
    agree(&database, &of_list, vec![right()]).await;
    agree(&database, &of_text, vec![right()]).await;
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
}

#[sqlx::test]
async fn a_review_stays_when_no_new_task_does_its_work(database: PgPool) {
    tables(&database).await;
    let list = |hash| [check("no-panic", "crates/list", hash)];
    for hash in ["1", "2"] {
        push(&database, SHOP, hash, &list(hash)).await.unwrap();
        let task = next(&database, Some(Kind::Suspect)).await.unwrap();
        answer(&database, &task, found(vec![place("a.rs")])).await.unwrap();
    }
    // The package is again as it was: the queue had this check.
    assert_eq!(push(&database, SHOP, "3", &list("1")).await.unwrap(), 0);
    assert_eq!(files(&next(&database, None).await.unwrap()), ["a.rs"]);
}

#[sqlx::test]
async fn a_package_that_changed_is_checked_on_its_difference(database: PgPool) {
    tables(&database).await;
    let suspect = async |commit: &str, rule: &str| {
        let package_hash = commit.to_owned();
        let check = Check { package_hash, ..check("no-panic", "crates/list", rule) };
        push(&database, SHOP, commit, &[check]).await.unwrap();
        next(&database, Some(Kind::Suspect)).await.unwrap()
    };
    let first = suspect("c1", "r1").await;
    assert_eq!(first.task.base, None);
    assert!(!told(SHOP, &first).unwrap().contains("git diff"));
    answer(&database, &first, found(vec![place("a.rs")])).await.unwrap();

    let second = suspect("c2", "r1").await;
    let text = told(SHOP, &second).unwrap();
    assert!(text.contains("Difference: git diff c1 c2 -- crates/list\n"), "{text}");
    assert!(text.contains(r#""file": "a.rs""#), "{text}");
    // A task that failed checked nothing.
    fail(&database, &second.ticket, "no access").await.unwrap().unwrap();
    for _ in 1..job_queue::MOST_FAILURES {
        let again = next(&database, Some(Kind::Suspect)).await.unwrap();
        fail(&database, &again.ticket, "no access").await.unwrap().unwrap();
    }
    let third = suspect("c3", "r1").await;
    assert_eq!(third.task.base.as_deref(), Some("c1"));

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
        let old = "UPDATE jobs SET added_at = added_at - INTERVAL '4 hours'";
        sqlx::query(old).execute(&database).await.unwrap();
    };
    pushed("c1").await;
    let first = next(&database, None).await.unwrap();
    answer(&database, &first, found(vec![])).await.unwrap();
    hours_pass().await;
    assert_eq!(pushed("c1").await, 0);

    // A check that runs is not quiet.
    pushed("c2").await;
    let change = next(&database, None).await.unwrap();
    hours_pass().await;
    assert_eq!(pushed("c2").await, 0);
    answer(&database, &change, found(vec![])).await.unwrap();
    assert_eq!(pushed("c2").await, 1);
    assert_eq!(pushed("c2").await, 0);

    // A change before the full check starts takes its place, and the hours start again.
    assert_eq!(pushed("c3").await, 1);
    let change = next(&database, None).await.unwrap();
    assert_eq!((change.task.full, change.task.base.as_deref()), (false, Some("c2")));
    assert!(next(&database, None).await.is_none());
    answer(&database, &change, found(vec![place("a.rs")])).await.unwrap();
    let review = next(&database, None).await.unwrap();
    agree(&database, &review, vec![right()]).await;
    assert_eq!(pushed("c3").await, 0);
    hours_pass().await;
    assert_eq!(pushed("c3").await, 1);

    // It is behind a new check of another package. Its review is a new one, also with the same hashes.
    let checks = [list("c3"), check("no-panic", "crates/text", "1")];
    assert_eq!(push(&database, SHOP, "c3", &checks).await.unwrap(), 1);
    assert_eq!(next(&database, None).await.unwrap().task.check.package, "crates/text");
    let full = next(&database, None).await.unwrap();
    assert_eq!((full.task.full, &full.task.base), (true, &None));
    answer(&database, &full, found(vec![place("a.rs"), place("b.rs")])).await.unwrap();
    let review = next(&database, None).await.unwrap();
    assert_eq!(files(&review), ["a.rs", "b.rs"]);
    agree(&database, &review, vec![right(), right()]).await;
    hours_pass().await;
    assert_eq!(push(&database, SHOP, "c3", &checks).await.unwrap(), 0);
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
    assert_eq!(added, (StatusCode::OK, "acme/shop: 1 new tasks of 1 checks.\n".to_owned()));
    assert_eq!(next(&database, None).await.unwrap().task.check.package, "crates/list");
}

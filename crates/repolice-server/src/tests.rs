//! Stories of the tasks, each in a new database.

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use repolice_core::{Check, Checks};
use sqlx::PgPool;
use tower::ServiceExt as _;

use crate::checks::{self, Answer, Found, Kind, Outcome, Place, Taken, checked, done, fail, take};
use crate::config::{Config, Origin};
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
    done(database, &task.ticket, &answer).await.unwrap()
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

    // The wrong one does not come back. The right one has a review again, also when nobody found it.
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
    let copy = next(&database, None).await.unwrap();
    assert_eq!((&*copy.task.check.rule, &*copy.task.commit), ("no-copy", "c1"));
    let panic = next(&database, None).await.unwrap();
    assert_eq!((&*panic.task.check.rule, &*panic.task.commit), ("no-panic", "c2"));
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
    assert!(said.contains("changed no report"), "{said}");
    let new = next(&database, None).await.unwrap();
    assert_eq!((new.kind, &*new.task.commit), (Kind::Suspect, "c3"));
    assert_eq!(answer(&database, &new, places()).await.unwrap(), "Saved.");
    assert_eq!(files(&next(&database, None).await.unwrap()), ["a.rs"]);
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

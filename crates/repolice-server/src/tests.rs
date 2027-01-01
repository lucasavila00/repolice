//! Stories of the tasks, each in a new database.

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use repolice_core::{Check, Checks};
use sqlx::PgPool;
use tower::ServiceExt as _;

use crate::checks::{self, Answer, Kind, Outcome, Place, Taken, done, fail, take};
use crate::config::{Config, Origin};
use crate::push::{self, Key};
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

fn place(file: &str) -> Place {
    Place {
        file: file.to_owned(),
        code: "list[0]".to_owned(),
        rule: "A function never panics.".to_owned(),
        fact: "An empty list panics.".to_owned(),
    }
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

async fn answer(database: &PgPool, task: &Taken, answer: Answer) -> Result<(), String> {
    done(database, &task.ticket, &answer).await.unwrap()
}

#[sqlx::test]
async fn a_place_goes_from_the_check_to_its_pull_request(database: PgPool) {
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
    assert_eq!(wrong_kind.unwrap_err(), "A suspect task needs `places`.");
    let empty = Answer::Places(vec![Place { fact: " ".to_owned(), ..place("a.rs") }]);
    assert_eq!(
        answer(&database, &list, empty).await.unwrap_err(),
        "A text of the answer is empty."
    );

    let places = vec![place("a.rs"), place("b.rs")];
    answer(&database, &text, Answer::Places(vec![])).await.unwrap();
    answer(&database, &list, Answer::Places(places.clone())).await.unwrap();
    let again = answer(&database, &list, Answer::Places(vec![])).await.unwrap_err();
    assert!(again.starts_with("No open task has this ticket"), "{again}");

    assert!(next(&database, Some(Kind::Suspect)).await.is_none());
    let review = next(&database, None).await.unwrap();
    assert_eq!((review.kind, &*review.task.check.package), (Kind::Review, "crates/list"));
    assert_eq!(review.places, places);
    let link = || "https://github.com/acme/shop/pull/12".to_owned();
    let one = Answer::Outcomes(vec![Outcome::PullRequest(link())]);
    let refused = answer(&database, &review, one).await.unwrap_err();
    assert_eq!(refused, "The task has 2 places, and you sent 1 outcomes.");
    let no_link = vec![Outcome::PullRequest(link()), Outcome::Issue("12".to_owned())];
    let refused = answer(&database, &review, Answer::Outcomes(no_link)).await.unwrap_err();
    assert_eq!(refused, "`12` is not a link.");
    let both = vec![Outcome::PullRequest(link()), Outcome::Issue(link())];
    answer(&database, &review, Answer::Outcomes(both)).await.unwrap();

    assert!(next(&database, None).await.is_none());
}

#[sqlx::test]
async fn a_place_comes_back_only_when_it_is_not_finished(database: PgPool) {
    tables(&database).await;
    let link = |path: &str| format!("https://github.com/acme/shop/{path}");
    let at = |package_hash: &str, rule_hash: &str| Check {
        package_hash: package_hash.to_owned(),
        ..check("no-panic", "crates/list", rule_hash)
    };
    // The places of the review after a check that finds the same two places.
    let found = async |check: Check| {
        push(&database, SHOP, "c", &[check]).await.unwrap();
        let task = next(&database, Some(Kind::Suspect)).await.unwrap();
        // White space does not count.
        let b = Place { code: "list [0]".to_owned(), ..place("b.rs") };
        answer(&database, &task, Answer::Places(vec![place("a.rs"), b])).await.unwrap();
        next(&database, Some(Kind::Review)).await
    };
    let review = found(at("p1", "r1")).await.unwrap();
    let ends = vec![Outcome::Issue(link("issues/1")), Outcome::PullRequest(link("pull/2"))];
    answer(&database, &review, Answer::Outcomes(ends)).await.unwrap();

    // Only the rule changed.
    assert!(found(at("p1", "r2")).await.is_none());
    // The package changed, and the place of the pull request is still there.
    let review = found(at("p2", "r2")).await.unwrap();
    assert_eq!(review.places.iter().map(|place| &*place.file).collect::<Vec<_>>(), ["b.rs"]);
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
    answer(&database, &panic, Answer::Places(vec![place("a.rs")])).await.unwrap();

    // The review waits until the next check has its answer.
    push(&database, SHOP, "c3", &checks("3")).await.unwrap();
    let task = next(&database, Some(Kind::Suspect)).await.unwrap();
    answer(&database, &task, Answer::Places(vec![place("b.rs")])).await.unwrap();
    let review = next(&database, None).await.unwrap();
    assert_eq!((&*review.task.commit, &*review.places[0].file), ("c3", "b.rs"));
    assert!(next(&database, None).await.is_none());

    // An AI gives it back.
    fail(&database, &review.ticket, "no access").await.unwrap().unwrap();
    assert!(next(&database, Some(Kind::Review)).await.is_some());
}

#[sqlx::test]
async fn a_wrong_place_stops_this_text_of_the_rule(database: PgPool) {
    tables(&database).await;
    let checks = [
        check("no-panic", "crates/list", "1"),
        check("no-panic", "crates/text", "1"),
        check("no-copy", "crates/text", "1"),
    ];
    push(&database, SHOP, "c1", &checks).await.unwrap();
    let list = next(&database, None).await.unwrap();
    answer(&database, &list, Answer::Places(vec![place("a.rs")])).await.unwrap();
    let review = next(&database, None).await.unwrap();
    let wrong = Outcome::Wrong("The list has an item.".to_owned());
    answer(&database, &review, Answer::Outcomes(vec![wrong])).await.unwrap();

    assert_eq!(next(&database, None).await.unwrap().task.check.rule, "no-copy");
    assert!(next(&database, None).await.is_none());
    // The corrected rule has another hash.
    push(&database, SHOP, "c2", &[check("no-panic", "crates/text", "2")]).await.unwrap();
    assert_eq!(next(&database, None).await.unwrap().task.commit, "c2");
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
    for path in ["/", "/jobs/1", "/connect"] {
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

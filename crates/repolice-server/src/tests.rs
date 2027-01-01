//! Stories of the queue, each in a new database.

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use sqlx::PgPool;
use tower::ServiceExt as _;

use crate::config::{Config, Origin};
use crate::queue::{Answer, Check, Kind, Outcome, Place, Taken, done, newest, push, take};
use crate::server::{Server, router};

const SHOP: &str = "acme/shop";
const ANA: &str = "ana@example.com";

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

async fn next(database: &PgPool, kind: Option<Kind>) -> Option<Taken> {
    take(database, SHOP, kind, ANA).await.unwrap()
}

async fn answer(database: &PgPool, task: &Taken, answer: Answer) -> Result<String, String> {
    done(database, &task.ticket, answer).await.unwrap()
}

#[sqlx::test]
async fn a_place_goes_from_the_check_to_its_pull_request(database: PgPool) {
    let checks = [check("no-panic", "crates/list", "1"), check("no-panic", "crates/text", "1")];
    assert_eq!(push(&database, SHOP, "c1", &checks).await.unwrap(), 2);
    // The same checks at another commit are not new.
    assert_eq!(push(&database, SHOP, "c2", &checks).await.unwrap(), 0);
    assert!(take(&database, "acme/other", None, ANA).await.unwrap().is_none());

    let (list, text) = (next(&database, None).await.unwrap(), next(&database, None).await.unwrap());
    assert_eq!(
        (&*list.package, &*text.package, &*list.commit),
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
    assert_eq!((review.kind, &*review.package), (Kind::Review, "crates/list"));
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
    assert!(newest(&database).await.unwrap().iter().all(|row| row.done_at.is_some()));
}

#[sqlx::test]
async fn two_ais_never_get_the_same_task(database: PgPool) {
    let checks: Vec<_> = (0..20).map(|n| check("no-panic", &format!("p{n}"), "1")).collect();
    push(&database, SHOP, "c1", &checks).await.unwrap();
    let takes = (0..25).map(|_| {
        let database = database.clone();
        tokio::spawn(async move { next(&database, None).await })
    });
    let mut packages = Vec::new();
    for taken in takes.collect::<Vec<_>>() {
        packages.extend(taken.await.unwrap().map(|task| task.package));
    }
    packages.sort();
    packages.dedup();
    assert_eq!(packages.len(), 20);
}

#[sqlx::test]
async fn a_task_with_no_answer_is_free_after_two_hours(database: PgPool) {
    push(&database, SHOP, "c1", &[check("no-panic", "crates/list", "1")]).await.unwrap();
    let pass = async |time: &str| {
        sqlx::query("UPDATE tasks SET taken_at = now() - $1::TEXT::INTERVAL")
            .bind(time)
            .execute(&database)
            .await
            .unwrap();
    };
    let lost = next(&database, None).await.unwrap();
    pass("119 minutes").await;
    assert!(next(&database, None).await.is_none());
    pass("121 minutes").await;
    let task = next(&database, None).await.unwrap();
    assert!(answer(&database, &lost, Answer::Places(vec![])).await.is_err());
    assert!(answer(&database, &task, Answer::Places(vec![])).await.is_ok());
}

#[sqlx::test]
async fn a_wrong_place_stops_this_text_of_the_rule(database: PgPool) {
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

    assert_eq!(next(&database, None).await.unwrap().rule, "no-copy");
    assert!(next(&database, None).await.is_none());
    // The corrected rule has another hash.
    push(&database, SHOP, "c2", &[check("no-panic", "crates/text", "2")]).await.unwrap();
    assert_eq!(next(&database, None).await.unwrap().commit, "c2");
}

#[sqlx::test]
async fn with_no_sign_in_there_is_no_queue(database: PgPool) {
    let config = Config {
        app_url: Origin::read("https://app.test").unwrap(),
        oidc_issuer_url: "https://issuer.test".to_owned(),
        oidc_client_id: "repolice".to_owned(),
        client_secret: "secret".to_owned(),
        token_signing_secret: "a secret of 32 characters or more".to_owned(),
    };
    push(&database, SHOP, "c1", &[check("no-panic", "crates/list", "1")]).await.unwrap();
    let app = router(&Server::new(config, database).unwrap());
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
    let home = send(Request::get("/").body(Body::empty()).unwrap()).await;
    let home = to_bytes(home.into_body(), usize::MAX).await.unwrap();
    let home = str::from_utf8(&home).unwrap();
    assert!(home.contains("Sign in") && !home.contains("crates/list"), "{home}");
}

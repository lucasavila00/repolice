//! The board of a queue that has nothing to do with repolice.
use std::time::Duration;

use job_queue::{NewJob, add, complete, migrate, pause_queue, take};
use job_queue_board::{Look, board, job};
use serde_json::json;
use sqlx::PgPool;

#[sqlx::test(migrations = false)]
async fn a_person_looks_at_the_parts_of_a_queue_and_at_a_job(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let db = &mut pool.acquire().await.unwrap();
    let page = board(db, "/jobs/", "/pause", &Look::default()).await.unwrap().into_string();
    assert!(page.contains("No jobs here."), "{page}");

    let new = |at: i32| NewJob {
        name: "mail".to_owned(),
        key: at.to_string(),
        group: String::new(),
        priority: 0,
        data: json!({ "to": format!("<{at}>"), "a&b": [1, { "deep": true }] }),
    };
    add(db, "post", &(1..=120).map(new).collect::<Vec<_>>()).await.unwrap();
    let taken = take(db, "post", None, "ana", Duration::from_secs(60)).await.unwrap().unwrap();
    let token = taken.lock_token.unwrap();

    let look = |text: &str| -> Look { serde_json::from_str(text).unwrap() };
    let first = board(db, "/jobs/", "/pause", &look(r#"{ "state": "waiting" }"#)).await.unwrap();
    let first = first.into_string();
    assert!(
        first.contains("1–50 of 119") && first.contains("?state=waiting&amp;page=2"),
        "{first}"
    );
    // A part after the end is the last one.
    let last =
        board(db, "/jobs/", "/pause", &look(r#"{ "page": "99" }"#)).await.unwrap().into_string();
    assert!(last.contains("101–120 of 120"), "{last}");
    let found =
        board(db, "/jobs/", "/pause", &look(r#"{ "find": "<7>" }"#)).await.unwrap().into_string();
    assert!(found.contains("1–1 of 1") && !found.contains("<7>"), "{found}");

    let page = job(db, taken.id).await.unwrap().unwrap().into_string();
    assert!(
        page.contains("Active") && page.contains("ana") && page.contains("&lt;1&gt;"),
        "{page}"
    );
    // Who has the token can end the job.
    assert!(!page.contains(&token));
    complete(db, &token, &json!({ "sent": true })).await.unwrap();
    let page = job(db, taken.id).await.unwrap().unwrap().into_string();
    assert!(page.contains("Completed") && page.contains("Result"), "{page}");
    assert!(job(db, 999).await.unwrap().is_none());
    let all = board(db, "/jobs/", "/pause", &Look::default()).await.unwrap().into_string();
    assert!(all.contains("Time left") && all.contains("≈"), "{all}");
    assert!(all.contains(r#"action="/pause""#) && all.contains("Pause<"), "{all}");
    pause_queue(db, "post").await.unwrap();
    let all = board(db, "/jobs/", "/pause", &Look::default()).await.unwrap().into_string();
    assert!(all.contains("Resume<") && all.contains("119 paused") && !all.contains("≈"), "{all}");
}

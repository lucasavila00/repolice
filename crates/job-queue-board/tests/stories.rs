//! The board of a queue that has nothing to do with repolice.
use std::time::Duration;

use job_queue::{NewJob, Which, add, complete, migrate, no_source, pause_queue, take};
use job_queue_board::{Board, Look, State, board, job};
use serde_json::json;
use sqlx::PgPool;

fn count(board: &Board, state: State) -> i64 {
    board.counts.iter().find(|count| count.state == state).unwrap().count
}

#[sqlx::test(migrations = false)]
async fn a_person_looks_at_the_parts_of_a_queue_and_at_a_job(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let db = &mut pool.acquire().await.unwrap();
    let empty = board(db, &Look::default()).await.unwrap();
    assert!(empty.jobs.is_empty() && empty.page == 1 && empty.queues.is_empty());

    let new = |at: i32| NewJob {
        name: "mail".to_owned(),
        key: at.to_string(),
        group: String::new(),
        priority: 0,
        most_attempts: 3,
        data: json!({ "to": format!("<{at}>"), "a&b": [1, { "deep": true }] }),
    };
    add(db, "post", &(1..=120).map(new).collect::<Vec<_>>()).await.unwrap();
    let taken = take(
        db,
        "post",
        Which { names: &["mail"], ..Which::default() },
        "ana",
        Duration::from_secs(60),
        no_source,
    )
    .await
    .unwrap()
    .unwrap();
    let token = taken.lock_token.unwrap();

    let waiting = Look { state: Some(State::Waiting), ..Look::default() };
    let waiting = board(db, &waiting).await.unwrap();
    assert_eq!((waiting.jobs.len(), count(&waiting, State::Waiting)), (50, 119));
    // A part after the end is the last one.
    let last = board(db, &Look { page: Some(99), ..Look::default() }).await.unwrap();
    assert_eq!((last.page, last.jobs.len()), (3, 20));
    let found = Look { find: Some("<7>".to_owned()), name: Some(String::new()), ..Look::default() };
    let found = board(db, &found).await.unwrap();
    assert_eq!((found.jobs.len(), &*found.jobs[0].data), (1, "a&b: [1, {deep: true}], to: <7>"));

    let one = job(db, taken.id).await.unwrap().unwrap();
    assert_eq!((one.row.state, one.row.worker.as_deref()), (State::Active, Some("ana")));
    assert!(one.locked_until.is_some() && !one.has_result);
    // Who has the token can end the job.
    assert!(!serde_json::to_string(&one).unwrap().contains(&token));
    complete(db, &token, &json!(null)).await.unwrap();
    let one = job(db, taken.id).await.unwrap().unwrap();
    assert!(one.row.state == State::Completed && one.has_result && one.locked_until.is_none());
    assert!(job(db, 999).await.unwrap().is_none());

    pause_queue(db, "post").await.unwrap();
    let all = board(db, &Look::default()).await.unwrap();
    assert!(all.speed.per_second.is_some() && all.queues[0].is_paused);
    assert_eq!((count(&all, State::Paused), count(&all, State::Waiting)), (119, 0));
    assert_eq!(all.job_names, ["mail"]);
}

//! Stories of the queue, each in a new database.
use std::time::Duration;

use job_queue::*;
use serde_json::json;
use sqlx::PgPool;

const HOUR: Duration = Duration::from_secs(3600);

fn job(name: &str, key: &str, priority: i32) -> NewJob {
    let data = json!({ "of": key });
    NewJob { name: name.into(), key: key.into(), group: name.into(), priority, data }
}

/// The data of the next job, and its token.
async fn next(db: &PgPool, name: Option<&str>, lock: Duration) -> Option<(String, String)> {
    let job = take(&mut db.acquire().await.unwrap(), "q", name, "ana", lock).await.unwrap()?;
    Some((job.data["of"].as_str().unwrap().to_owned(), job.lock_token.unwrap()))
}

#[sqlx::test(migrations = false)]
async fn a_job_is_added_one_time_and_ends_one_time(pool: PgPool) {
    migrate(&pool).await.unwrap();
    migrate(&pool).await.unwrap();
    let db = &mut pool.acquire().await.unwrap();
    let jobs = [job("mail", "a", 0), job("mail", "b", 0), job("mail", "b", 0), job("call", "c", 1)];
    assert_eq!(add(db, "q", &jobs).await.unwrap(), 3);
    assert_eq!(add(db, "q", &jobs).await.unwrap(), 0);
    assert!(take(db, "other", None, "ana", HOUR).await.unwrap().is_none());

    assert_eq!(next(&pool, Some("mail"), HOUR).await.unwrap().0, "a");
    let (of, token) = next(&pool, None, HOUR).await.unwrap();
    assert_eq!(of, "c");
    assert_eq!(locked(db, &token).await.unwrap().unwrap().name, "call");
    assert!(complete(db, &token, &json!([1])).await.unwrap());
    assert!(!complete(db, &token, &json!([2])).await.unwrap());
    assert!(!fail(db, &token, "late").await.unwrap());
    assert!(locked(db, &token).await.unwrap().is_none());
    assert_eq!(add(db, "q", &jobs).await.unwrap(), 0);
    assert_eq!(newest(db, 9).await.unwrap().last().unwrap().result, Some(json!([1])));
}

#[sqlx::test(migrations = false)]
async fn two_workers_never_have_the_same_job(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let jobs: Vec<_> = (0..20).map(|n| job("mail", &n.to_string(), 0)).collect();
    add(&mut pool.acquire().await.unwrap(), "q", &jobs).await.unwrap();
    let takes = (0..25).map(|_| {
        let pool = pool.clone();
        tokio::spawn(async move { next(&pool, None, HOUR).await })
    });
    let mut taken = Vec::new();
    for take in takes.collect::<Vec<_>>() {
        taken.extend(take.await.unwrap().map(|job| job.0));
    }
    taken.sort();
    taken.dedup();
    assert_eq!(taken.len(), 20);
}

#[sqlx::test(migrations = false)]
async fn a_job_comes_back_after_its_lock_and_after_a_failure(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let db = &mut pool.acquire().await.unwrap();
    add(db, "q", &[job("mail", "a", 0)]).await.unwrap();
    let (_, lost) = next(&pool, None, Duration::ZERO).await.unwrap();
    let (_, second) = next(&pool, None, HOUR).await.unwrap();
    assert!(!complete(db, &lost, &json!(1)).await.unwrap());
    assert!(next(&pool, None, HOUR).await.is_none());
    assert!(fail(db, &second, "no network").await.unwrap());
    let (_, third) = next(&pool, None, HOUR).await.unwrap();
    assert!(fail(db, &third, "no network").await.unwrap());
    assert!(next(&pool, None, HOUR).await.is_none());
    let job = newest(db, 9).await.unwrap().remove(0);
    assert!(job.finished_at.is_some() && job.result.is_none());
    assert_eq!(job.error.as_deref(), Some("no network"));
}

#[sqlx::test(migrations = false)]
async fn a_group_can_stop_and_a_waiting_job_can_go(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let db = &mut pool.acquire().await.unwrap();
    pause(db, "q", "mail").await.unwrap();
    add(db, "q", &[job("mail", "a", 0), job("mail", "b", 0)]).await.unwrap();
    assert!(next(&pool, None, HOUR).await.is_none());
    resume(db, "q", "mail").await.unwrap();
    assert_eq!(next(&pool, None, HOUR).await.unwrap().0, "a");

    let waiting = waiting(db, "q", "mail").await.unwrap();
    assert_eq!(waiting.iter().map(|job| &job.data["of"]).collect::<Vec<_>>(), ["b"]);
    let all: Vec<_> = newest(db, 9).await.unwrap().iter().map(|job| job.id).collect();
    // The job that a worker has stays.
    assert_eq!(remove(db, &all).await.unwrap(), 1);
    assert_eq!(add(db, "q", &[job("mail", "b", 0)]).await.unwrap(), 1);
}

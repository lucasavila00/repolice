//! Stories of the queue, each in a new database.
use std::time::Duration;

use job_queue::view::{Filter, JobView, State, counts, ended, jobs, kinds, speed};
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

/// Each job, as a page shows it.
async fn all(pool: &PgPool) -> Vec<JobView> {
    jobs(&mut pool.acquire().await.unwrap(), &Filter::default(), None, 0, 99).await.unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_job_is_added_one_time_and_ends_one_time(pool: PgPool) {
    migrate(&pool).await.unwrap();
    migrate(&pool).await.unwrap();
    let db = &mut pool.acquire().await.unwrap();
    let new = [job("mail", "a", 0), job("mail", "b", 0), job("mail", "b", 0), job("call", "c", 1)];
    assert_eq!(add(db, "q", &new).await.unwrap(), 3);
    assert_eq!(add(db, "q", &new).await.unwrap(), 0);
    assert!(take(db, "other", None, "ana", HOUR).await.unwrap().is_none());

    assert_eq!(next(&pool, Some("mail"), HOUR).await.unwrap().0, "a");
    let (of, token) = next(&pool, None, HOUR).await.unwrap();
    assert_eq!(of, "c");
    assert_eq!(locked(db, &token).await.unwrap().unwrap().name, "call");
    assert!(complete(db, &token, &json!([1])).await.unwrap());
    assert!(!complete(db, &token, &json!([2])).await.unwrap());
    assert!(!fail(db, &token, "late").await.unwrap());
    assert!(locked(db, &token).await.unwrap().is_none());
    assert_eq!(add(db, "q", &new).await.unwrap(), 0);
    assert_eq!(all(&pool).await.last().unwrap().result, Some(json!([1])));
}

#[sqlx::test(migrations = false)]
async fn two_workers_never_have_the_same_job(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let new: Vec<_> = (0..20).map(|n| job("mail", &n.to_string(), 0)).collect();
    add(&mut pool.acquire().await.unwrap(), "q", &new).await.unwrap();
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
    let job = all(&pool).await.remove(0);
    assert!(job.finished_at.is_some() && job.result.is_none());
    assert_eq!(job.error.as_deref(), Some("no network"));
}

#[sqlx::test(migrations = false)]
async fn the_job_of_a_cancelled_worker_comes_back_with_no_failure(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let db = &mut pool.acquire().await.unwrap();
    add(db, "q", &[job("mail", "a", 0)]).await.unwrap();
    let id = all(&pool).await.remove(0).id;
    assert!(!release(db, "q", id).await.unwrap());
    for _ in 0..MOST_FAILURES {
        let (_, cancelled) = next(&pool, None, HOUR).await.unwrap();
        assert!(!release(db, "other", id).await.unwrap());
        assert!(release(db, "q", id).await.unwrap());
        assert!(!complete(db, &cancelled, &json!(1)).await.unwrap());
    }
    let (_, token) = next(&pool, None, HOUR).await.unwrap();
    assert!(fail(db, &token, "no network").await.unwrap());
    let (_, token) = next(&pool, None, HOUR).await.unwrap();
    assert!(complete(db, &token, &json!(1)).await.unwrap());
    assert!(!release(db, "q", id).await.unwrap());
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

    let open = open(db, "q", "mail").await.unwrap();
    assert_eq!(open.iter().map(|job| &job.data["of"]).collect::<Vec<_>>(), ["a", "b"]);
    let ids: Vec<_> = all(&pool).await.iter().map(|job| job.id).collect();
    // The job that a worker has stays.
    assert_eq!(remove(db, &ids).await.unwrap(), 1);
    assert_eq!(add(db, "q", &[job("mail", "b", 0)]).await.unwrap(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_new_job_takes_the_place_of_one_that_waits(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let db = &mut pool.acquire().await.unwrap();
    add(db, "q", &[job("mail", "a", 0), job("mail", "b", 0), job("mail", "c", 0)]).await.unwrap();
    let ids: Vec<_> = open(db, "q", "mail").await.unwrap().iter().map(|job| job.id).collect();
    assert!(replace(db, "q", ids[0], &job("mail", "a2", 0)).await.unwrap());
    // The queue has the key, or the job is of another queue.
    assert!(!replace(db, "q", ids[0], &job("mail", "b", 0)).await.unwrap());
    assert!(!replace(db, "other", ids[0], &job("mail", "x", 0)).await.unwrap());
    // The lock of the first worker ended, and its job is another one now.
    let (of, lost) = next(&pool, None, Duration::ZERO).await.unwrap();
    assert_eq!(of, "a2");
    assert!(replace(db, "q", ids[0], &job("mail", "a3", 0)).await.unwrap());
    assert!(!complete(db, &lost, &json!(1)).await.unwrap());
    let (of, token) = next(&pool, None, HOUR).await.unwrap();
    assert_eq!(of, "a3");
    assert!(!replace(db, "q", ids[0], &job("mail", "a4", 0)).await.unwrap());
    complete(db, &token, &json!(1)).await.unwrap();
    assert!(!replace(db, "q", ids[0], &job("mail", "a4", 0)).await.unwrap());

    let newer = after(db, "q", ids[0], "mail", &json!({ "of": "c" })).await.unwrap();
    assert_eq!(newer.iter().map(|job| job.id).collect::<Vec<_>>(), [ids[2]]);
    let all = after(db, "q", 0, "mail", &json!({})).await.unwrap();
    assert_eq!(all.iter().map(|job| job.id).collect::<Vec<_>>(), ids);
    assert_eq!((&all[0].result, &all[1].result), (&Some(json!(1)), &None));

    let (_, token) = next(&pool, None, HOUR).await.unwrap();
    set_data(db, &token, &json!({ "of": "b", "more": 1 })).await.unwrap();
    assert_eq!(locked(db, &token).await.unwrap().unwrap().data["more"], 1);
    assert!(completed(db, "q", "mail", &json!({ "of": "b" })).await.unwrap().is_empty());
    complete(db, &token, &json!(2)).await.unwrap();
    let ended = completed(db, "q", "mail", &json!({ "of": "b" })).await.unwrap();
    assert_eq!(ended.iter().map(|job| job.id).collect::<Vec<_>>(), [ids[1]]);
}

#[sqlx::test(migrations = false)]
async fn a_page_sees_the_state_of_each_job_and_how_fast_they_end(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let db = &mut pool.acquire().await.unwrap();
    let new: Vec<_> = ["a", "b", "c", "d", "e"].map(|key| job("mail", key, 0)).into();
    add(db, "q", &new).await.unwrap();
    add(db, "other", &[job("call", "a_b", 0)]).await.unwrap();
    pause(db, "other", "call").await.unwrap();
    let (_, done) = next(&pool, None, HOUR).await.unwrap();
    complete(db, &done, &json!({ "sent": "Zoe" })).await.unwrap();
    for _ in 0..MOST_FAILURES {
        let (of, token) = next(&pool, None, HOUR).await.unwrap();
        assert_eq!(of, "b");
        fail(db, &token, "no network").await.unwrap();
    }
    next(&pool, None, HOUR).await.unwrap();

    let keys = |jobs: Vec<JobView>| jobs.into_iter().map(|job| job.key).collect::<Vec<_>>();
    assert_eq!(keys(all(&pool).await), ["c", "d", "e", "a_b", "b", "a"]);
    let every = Filter::default();
    let mut states = counts(db, &every).await.unwrap();
    states.sort_by_key(|(state, _)| state.name());
    use State::{Active, Completed, Failed, Paused, Waiting};
    assert_eq!(states, [(Active, 1), (Completed, 1), (Failed, 1), (Paused, 1), (Waiting, 2)]);
    assert_eq!(keys(jobs(db, &every, Some(Waiting), 1, 1).await.unwrap()), ["e"]);

    // A part of a text, and no pattern.
    let find = |text: &str| Filter { find: Some(text.to_owned()), ..Filter::default() };
    assert_eq!(keys(jobs(db, &find("zoe"), None, 0, 9).await.unwrap()), ["a"]);
    assert_eq!(keys(jobs(db, &find("a_b"), None, 0, 9).await.unwrap()), ["a_b"]);
    let other = Filter { queue: Some("other".into()), ..Filter::default() };
    assert_eq!(counts(db, &other).await.unwrap(), [(Paused, 1)]);
    let kinds = kinds(db).await.unwrap();
    let kinds: Vec<_> = kinds.iter().map(|kind| (&*kind.queue, &*kind.name)).collect();
    assert_eq!(kinds, [("other", "call"), ("q", "mail")]);

    let fast = speed(db, &every).await.unwrap();
    assert_eq!(fast.recent, 2);
    assert!(fast.per_second().unwrap() > 0.0 && fast.median_seconds.is_some());
    let idle = speed(db, &other).await.unwrap();
    assert!(idle.per_second().is_none() && idle.oldest_waiting_seconds.is_none());
    let slots = ended(db, &every).await.unwrap();
    assert_eq!(slots.len(), 24);
    let sum = slots.iter().fold((0, 0), |sum, slot| (sum.0 + slot.completed, sum.1 + slot.failed));
    assert_eq!(sum, (1, 1));
}

#[sqlx::test(migrations = false)]
async fn a_queue_can_stop_and_its_worker_can_end_its_job(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let db = &mut pool.acquire().await.unwrap();
    add(db, "q", &[job("mail", "a", 0), job("call", "b", 0), job("call", "c", 0)]).await.unwrap();
    add(db, "other", &[job("mail", "d", 0)]).await.unwrap();
    pause(db, "q", "call").await.unwrap();
    let (_, token) = next(&pool, None, HOUR).await.unwrap();
    pause_queue(db, "q").await.unwrap();
    pause_queue(db, "q").await.unwrap();
    assert!(is_paused(db, "q").await.unwrap() && !is_paused(db, "other").await.unwrap());
    assert!(complete(db, &token, &json!(1)).await.unwrap());
    add(db, "q", &[job("mail", "e", 0)]).await.unwrap();
    assert!(next(&pool, None, HOUR).await.is_none());
    assert!(take(db, "other", None, "ana", HOUR).await.unwrap().is_some());

    // The pause of the group stays.
    resume_queue(db, "q").await.unwrap();
    assert_eq!(next(&pool, None, HOUR).await.unwrap().0, "e");
    assert!(next(&pool, None, HOUR).await.is_none());
}

//! Stories of the queue, each in a new database.
use std::time::Duration;

use job_queue::view::{Filter, JobView, State, counts, ended, jobs, kinds, speed};
use job_queue::*;
use serde_json::json;
use sqlx::{PgConnection, PgPool};

const HOUR: Duration = Duration::from_secs(3600);

fn job(name: &str, key: &str, priority: i32) -> NewJob {
    let data = json!({ "of": key });
    let (name, group) = (name.to_owned(), name.to_owned());
    NewJob { name, key: key.into(), group, priority, most_attempts: 3, data }
}

fn named<'a>(names: &'a [&'a str]) -> Which<'a> {
    Which { names, ..Which::default() }
}

/// The data of the next job, and its token.
async fn next(db: &PgPool, name: Option<&str>, lock: Duration) -> Option<(String, String)> {
    let names = name.map_or(vec!["mail", "call"], |name| vec![name]);
    let db = &mut db.acquire().await.unwrap();
    let job = take(db, "q", named(&names), "ana", lock, no_source).await.unwrap()?;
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
    assert!(take(db, "other", named(&["mail"]), "ana", HOUR, no_source).await.unwrap().is_none());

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
    assert!(release(db, "q", id).await.unwrap().is_none());
    for _ in 0..3 {
        let (_, cancelled) = next(&pool, None, HOUR).await.unwrap();
        assert!(release(db, "other", id).await.unwrap().is_none());
        assert!(release(db, "q", id).await.unwrap().is_some());
        assert!(!complete(db, &cancelled, &json!(1)).await.unwrap());
    }
    let (_, token) = next(&pool, None, HOUR).await.unwrap();
    assert!(fail(db, &token, "no network").await.unwrap());
    let (_, token) = next(&pool, None, HOUR).await.unwrap();
    assert!(complete(db, &token, &json!(1)).await.unwrap());
    assert!(release(db, "q", id).await.unwrap().is_none());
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

    let open = open(db, "q", &["mail"]).await.unwrap();
    assert_eq!(open.iter().map(|job| &job.data["of"]).collect::<Vec<_>>(), ["a", "b"]);
    let ids: Vec<_> = all(&pool).await.iter().map(|job| job.id).collect();
    // The worker that has a job finds it no more.
    let token =
        sqlx::query_scalar::<_, String>("SELECT lock_token FROM jobs WHERE lock_token IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(queue_of(db, &token).await.unwrap().as_deref(), Some("q"));
    assert_eq!(remove(db, &ids).await.unwrap(), 2);
    assert!(!complete(db, &token, &json!(1)).await.unwrap());
    assert_eq!(add(db, "q", &[job("mail", "b", 0)]).await.unwrap(), 1);
}

#[sqlx::test(migrations = false)]
async fn jobs_are_found_by_a_part_of_their_data(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let db = &mut pool.acquire().await.unwrap();
    add(db, "q", &[job("mail", "a", 0), job("mail", "b", 0), job("mail", "c", 0)]).await.unwrap();
    let ids: Vec<_> = open(db, "q", &["mail"]).await.unwrap().iter().map(|job| job.id).collect();
    let (_, token) = next(&pool, None, HOUR).await.unwrap();
    complete(db, &token, &json!(1)).await.unwrap();

    let newer = after(db, "q", ids[0], "mail", &json!({ "of": "c" })).await.unwrap();
    assert_eq!(newer.iter().map(|job| job.id).collect::<Vec<_>>(), [ids[2]]);
    let all = after(db, "q", 0, "mail", &json!({})).await.unwrap();
    assert_eq!(all.iter().map(|job| job.id).collect::<Vec<_>>(), ids);
    assert_eq!((&all[0].result, &all[1].result), (&Some(json!(1)), &None));

    let (_, token) = next(&pool, None, HOUR).await.unwrap();
    set_data(db, &token, &json!({ "of": "b", "more": 1 })).await.unwrap();
    assert_eq!(locked(db, &token).await.unwrap().unwrap().data["more"], 1);
    assert!(completed(db, "q", &["mail"], &json!({ "of": "b" })).await.unwrap().is_empty());
    complete(db, &token, &json!(2)).await.unwrap();
    let ended = completed(db, "q", &["mail"], &json!({ "of": "b" })).await.unwrap();
    assert_eq!(ended.iter().map(|job| job.id).collect::<Vec<_>>(), [ids[1]]);
}

#[sqlx::test(migrations = false)]
async fn a_worker_can_leave_a_job_for_another_one(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let db = &mut pool.acquire().await.unwrap();
    add(db, "q", &[job("mail", "a", 1), job("mail", "b", 0)]).await.unwrap();
    let (a, b) = (json!({ "of": "a" }), json!({ "of": "b" }));
    let job =
        take(db, "q", Which { has_not: Some(&a), ..named(&["mail"]) }, "ana", HOUR, no_source)
            .await
            .unwrap()
            .unwrap();
    assert_eq!(job.data["of"], "b");
    assert!(
        take(db, "q", Which { has_not: Some(&a), ..named(&["mail"]) }, "ana", HOUR, no_source)
            .await
            .unwrap()
            .is_none()
    );
    let only_b = Which { has: Some(&b), ..named(&["mail"]) };
    assert!(take(db, "q", only_b, "ben", HOUR, no_source).await.unwrap().is_none());
    let job =
        take(db, "q", Which { has_not: Some(&b), ..named(&["mail"]) }, "ben", HOUR, no_source)
            .await
            .unwrap()
            .unwrap();
    assert_eq!(job.data["of"], "a");
}

/// Asks with a source that gives the job `key`, which a worker can take one time: the data of the job, and if the source was asked.
async fn ask(pool: &PgPool, key: &str, lock: Duration) -> (Option<String>, bool) {
    let mut is_asked = false;
    let source = async |_: &mut PgConnection| {
        is_asked = true;
        Ok::<_, sqlx::Error>(Some(NewJob { most_attempts: 1, ..job("search", key, 0) }))
    };
    let db = &mut pool.acquire().await.unwrap();
    let job = take(db, "q", named(&["mail", "search"]), "ana", lock, source).await.unwrap();
    (job.map(|job| job.data["of"].as_str().unwrap().to_owned()), is_asked)
}

#[sqlx::test(migrations = false)]
async fn a_source_makes_a_job_when_none_waits(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let db = &mut pool.acquire().await.unwrap();
    add(db, "q", &[job("mail", "a", 0)]).await.unwrap();
    assert_eq!(ask(&pool, "x", HOUR).await, (Some("a".to_owned()), false));
    assert_eq!(ask(&pool, "x", HOUR).await, (Some("x".to_owned()), true));
    // The queue had this key, and no other worker gets the job.
    assert_eq!(ask(&pool, "x", HOUR).await, (None, true));
    assert!(next(&pool, Some("search"), HOUR).await.is_none());
    let made = all(&pool).await.into_iter().find(|job| job.key == "x").unwrap();
    assert_eq!((made.state, made.attempts, &*made.locked_by.unwrap()), (State::Active, 1, "ana"));

    pause(db, "q", "search").await.unwrap();
    assert_eq!(ask(&pool, "y", HOUR).await.0, None);
    resume(db, "q", "search").await.unwrap();
    pause_queue(db, "q").await.unwrap();
    assert_eq!(ask(&pool, "y", HOUR).await, (None, false));
    resume_queue(db, "q").await.unwrap();
    assert_eq!(ask(&pool, "y", HOUR).await, (Some("y".to_owned()), true));
}

#[sqlx::test(migrations = false)]
async fn a_job_ends_with_its_last_lock(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let db = &mut pool.acquire().await.unwrap();
    add(db, "q", &[NewJob { most_attempts: 1, ..job("mail", "a", 0) }]).await.unwrap();
    let (_, lost) = next(&pool, None, Duration::ZERO).await.unwrap();
    // A page knows it before the next `take`.
    let seen = all(&pool).await.remove(0);
    assert!(seen.state == State::Failed && seen.finished_at.is_some() && seen.error.is_none());
    assert!(next(&pool, None, HOUR).await.is_none());
    let seen = all(&pool).await.remove(0);
    assert!(seen.state == State::Failed && seen.error.is_some());
    assert!(!complete(db, &lost, &json!(1)).await.unwrap());
    assert!(open(db, "q", &["mail"]).await.unwrap().is_empty());
    assert_eq!(failed(db, "q", &["mail"], &json!({ "of": "a" })).await.unwrap().len(), 1);
    assert!(failed(db, "q", &["mail"], &json!({ "of": "b" })).await.unwrap().is_empty());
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
    for _ in 0..3 {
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
    assert!(take(db, "other", named(&["mail"]), "ana", HOUR, no_source).await.unwrap().is_some());

    // The pause of the group stays.
    resume_queue(db, "q").await.unwrap();
    assert_eq!(next(&pool, None, HOUR).await.unwrap().0, "e");
    assert!(next(&pool, None, HOUR).await.is_none());
}

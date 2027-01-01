//! # What it is
//!
//! The page of `job-queue`, like Bull Board: the jobs of each queue, how fast they end, and the JSON of each one.
//!
//! # What it refuses
//!
//! - **What a job means.** It knows a queue, a name, a state and JSON. An app that wants its own words makes its own page.
//! - **A change of a job.** It only reads, and has one control: the form that stops and starts a queue. The app does what it asks.
//! - **The sign-in and the routes.** The app decides who sees the page, and puts it in its own one.
//!
//! # What it exports
//!
//! | Item | What it does |
//! | --- | --- |
//! | `board` | The list: the filters, the numbers, the chart and the jobs in parts. `Look` is its query string |
//! | `job` | One job with its times, its data and its result |
//! | `Pause` | What the form of a queue sends to the app |
//! | `STYLE` | The CSS of the two. Put it in the page |
//!
//! The list gets its new numbers each five seconds.
mod json;
mod time;

use chrono::{DateTime, Utc};
use job_queue::view::{self, Ended, Filter, JobView, Kind, Queue, Speed, State};
use maud::{Html, html};
use serde::Deserialize;
use sqlx::PgConnection;
use url::form_urlencoded::Serializer;

use crate::time::{about, ago, long, moment};

/// The CSS of the board.
pub const STYLE: &str = include_str!("board.css");

/// Reads the list again each five seconds, when a person looks at it and has nothing open in it.
const LIVE: Html = Html::from_already_escaped_const(include_str!("live.js"));

/// The jobs of one part.
const MOST: i64 = 50;

/// What the person looks at: the query string of the list. An empty text is no filter.
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Look {
    queue: String,
    name: String,
    state: String,
    find: String,
    page: String,
}

impl Look {
    fn filter(&self) -> Filter {
        let some = |text: &str| Some(text.trim().to_owned()).filter(|text| !text.is_empty());
        Filter { queue: some(&self.queue), name: some(&self.name), find: some(&self.find) }
    }

    /// The query string of the same jobs, in another state and part.
    fn link(&self, state: Option<State>, page: i64) -> String {
        let state = state.map_or("", State::name);
        let page = if page > 1 { page.to_string() } else { String::new() };
        let mut query = Serializer::new(String::new());
        for (name, value) in [
            ("queue", &*self.queue),
            ("name", &self.name),
            ("state", state),
            ("find", &self.find),
            ("page", &page),
        ] {
            if !value.is_empty() {
                query.append_pair(name, value);
            }
        }
        format!("?{}", query.finish())
    }
}

/// The form of a queue. The app calls `pause_queue` or `resume_queue`, and sends the browser back to `back`.
#[derive(Deserialize)]
pub struct Pause {
    /// The queue.
    pub queue: String,
    /// Stop it, or start it.
    pub stop: bool,
    /// The query string of the list: it starts with `?`.
    pub back: String,
}

/// The list. The link of a job is `jobs` and its number. The form of a queue goes to `pause`.
pub async fn board(
    db: &mut PgConnection,
    jobs: &str,
    pause: &str,
    look: &Look,
) -> sqlx::Result<Html> {
    let filter = look.filter();
    let state = State::of(&look.state);
    let counts = view::counts(db, &filter).await?;
    let count = |state| counts.iter().find(|(of, _)| *of == state).map_or(0, |(_, count)| *count);
    let all: i64 = counts.iter().map(|(_, count)| count).sum();
    let shown = state.map_or(all, count);
    let pages = (shown + MOST - 1) / MOST;
    let page = look.page.parse().unwrap_or(1).clamp(1, pages.max(1));
    let skip = (page - 1) * MOST;
    let rows = view::jobs(db, &filter, state, skip, MOST).await?;
    let speed = view::speed(db, &filter).await?;
    let ended = view::ended(db, &filter).await?;
    let kinds = view::kinds(db).await?;
    let queues = view::queues(db, &filter).await?;
    let now = Utc::now();
    Ok(html! {
        div.board {
            (filters(look, &kinds))
            div #live {
                @for queue in &queues { (control(pause, queue, &look.link(state, page))) }
                (numbers(now, &speed, all, count))
                (chart(&ended))
                nav.states aria-label="State" {
                    a href=(look.link(None, 1)) aria-current=[state.is_none().then_some("page")] {
                        "All " span { (thousands(all)) }
                    }
                    @for of in State::ALL {
                        a href=(look.link(Some(of), 1)) aria-current=[(state == Some(of)).then_some("page")] {
                            (label(of)) " " span { (thousands(count(of))) }
                        }
                    }
                }
                @if rows.is_empty() {
                    p.empty { "No jobs here." }
                } @else {
                    div.scroll { table.jobs {
                        thead { tr { th { "Job" } th { "State" } th { "Data" } th { "Worker" } th.number { "Attempts" } th.number { "Time" } } }
                        tbody { @for job in &rows { (row(now, jobs, job)) } }
                    } }
                    nav.pages aria-label="Parts of the list" {
                        span { (thousands(skip + 1)) "–" (thousands(skip + i64::try_from(rows.len()).unwrap_or(0))) " of " (thousands(shown)) }
                        (step("First", look.link(state, 1), page > 1))
                        (step("Previous", look.link(state, page - 1), page > 1))
                        (step("Next", look.link(state, page + 1), page < pages))
                        (step("Last", look.link(state, pages), page < pages))
                    }
                }
            }
        }
        script { (LIVE) }
    })
}

/// A queue with its one button.
fn control(pause: &str, queue: &Queue, back: &str) -> Html {
    let Queue { name, is_paused } = queue;
    html! { form.queue .stopped[*is_paused] method="post" action=(pause) {
        strong { (name) }
        span { @if *is_paused { "Paused. Workers get no new jobs, and end those that they have." } @else { "Running" } }
        input type="hidden" name="queue" value=(name);
        input type="hidden" name="back" value=(back);
        button.second name="stop" value=(!is_paused) { @if *is_paused { "Resume" } @else { "Pause" } }
    } }
}

fn step(text: &str, link: String, is_there: bool) -> Html {
    html! { @if is_there { a href=(link) { (text) } } @else { span.off { (text) } } }
}

fn filters(look: &Look, kinds: &[Kind]) -> Html {
    let mut queues: Vec<_> = kinds.iter().map(|kind| &*kind.queue).collect();
    queues.dedup();
    let in_queue = |kind: &&Kind| look.queue.is_empty() || kind.queue == look.queue;
    let mut names: Vec<_> = kinds.iter().filter(in_queue).map(|kind| &*kind.name).collect();
    names.sort_unstable();
    names.dedup();
    let choice = |label: &str, name: &str, all: &str, now: &str, of: &[&str]| {
        html! { label { (label) select name=(name) onchange="this.form.requestSubmit()" {
            option value="" { (all) }
            @for one in of { option value=(one) selected[*one == now] { (one) } }
        } } }
    };
    html! { form.filters method="get" {
        (choice("Queue", "queue", "All queues", &look.queue, &queues))
        (choice("Name", "name", "All names", &look.name, &names))
        label.find { "Search" input type="search" name="find" value=(look.find) placeholder="Key, JSON, worker or error"; }
        @if !look.state.is_empty() { input type="hidden" name="state" value=(look.state); }
        button { "Search" }
    } }
}

fn numbers(now: DateTime<Utc>, speed: &Speed, all: i64, count: impl Fn(State) -> i64) -> Html {
    let ended = count(State::Completed) + count(State::Failed);
    let open = count(State::Waiting) + count(State::Active);
    let paused = count(State::Paused);
    #[expect(clippy::cast_precision_loss, reason = "a number of jobs is small")]
    let left = speed.per_second().map(|rate| open as f64 / rate);
    let percent = (ended * 100).checked_div(all).unwrap_or(0);
    let tile = |label: &str, value: String, about: Html| {
        html! { div.tile { dt { (label) } dd { strong { (value) } small { (about) } } } }
    };
    html! { dl.numbers {
        (tile("Done", format!("{percent}%"), html! {
            progress max=(all.max(1)) value=(ended) aria-label="Done" {}
            (thousands(ended)) " of " (thousands(all))
        }))
        (match (open, left) {
            (0, _) if paused > 0 => tile("Time left", "–".to_owned(), html! { (thousands(paused)) " paused" }),
            (0, _) => tile("Time left", "–".to_owned(), html! { "No open jobs" }),
            (_, None) => tile("Time left", "–".to_owned(), html! { "No job ended in the last 15 minutes" }),
            (_, Some(left)) => tile("Time left", format!("≈ {}", about(left)), html! {
                (thousands(open)) " open, at the speed of now"
                @if paused > 0 { ", without " (thousands(paused)) " paused" }
            }),
        })
        (tile("Speed", speed.per_second().map_or("–".to_owned(), |rate| format!("{} / hour", per_hour(rate))), html! { "Jobs that ended, last 15 minutes" }))
        (tile("Run time", speed.median_seconds.map_or("–".to_owned(), long), html! {
            @match speed.slow_seconds { Some(slow) => { "Median. 95% are under " (long(slow)) } None => { "Median, last 24 hours" } }
        }))
        (tile("Oldest waiting", speed.oldest_waiting_seconds.map_or("–".to_owned(), long), html! {
            "Since it was added"
        }))
        // The time of the numbers: a person sees when they stop.
        p.at { "At " (moment(now)) }
    } }
}

fn per_hour(per_second: f64) -> String {
    let rate = per_second * 3600.0;
    if rate < 10.0 { format!("{rate:.1}") } else { format!("{rate:.0}") }
}

/// The jobs that ended in each five minutes: a column for each, with its numbers in a tip and in a table.
fn chart(ended: &[Ended]) -> Html {
    let most = ended.iter().map(|slot| slot.completed + slot.failed).max().unwrap_or(0);
    if most == 0 {
        return html! { p.empty { "No job ended in the last two hours." } };
    }
    let height = |count: i64| format!("flex-grow:{count}");
    let clock = |slot: &Ended| slot.from.format("%H:%M").to_string();
    html! { figure.chart {
        figcaption {
            "Jobs that ended, each 5 minutes (UTC)"
            span.key { i.completed {} "Completed" }
            span.key { i.failed {} "Failed" }
        }
        div.plot {
            span.most { (thousands(most)) }
            @for (at, slot) in ended.iter().enumerate() {
                div.slot tabindex="0" aria-label={ (clock(slot)) ": " (slot.completed) " completed, " (slot.failed) " failed" } {
                    div.air style=(height(most - slot.completed - slot.failed)) {}
                    @if slot.failed > 0 { div.failed style=(height(slot.failed)) {} }
                    @if slot.completed > 0 { div.completed style=(height(slot.completed)) {} }
                    span.tip { strong { (clock(slot)) } br; (slot.completed) " completed" br; (slot.failed) " failed" }
                    @if at % 6 == 0 { span.tick { (clock(slot)) } }
                }
            }
        }
        details { summary { "As a table" } table {
            thead { tr { th { "From (UTC)" } th.number { "Completed" } th.number { "Failed" } } }
            tbody { @for slot in ended.iter().rev() { tr { td { (clock(slot)) } td.number { (slot.completed) } td.number { (slot.failed) } } } }
        } }
    } }
}

const fn label(state: State) -> &'static str {
    match state {
        State::Active => "Active",
        State::Waiting => "Waiting",
        State::Paused => "Paused",
        State::Completed => "Completed",
        State::Failed => "Failed",
    }
}

fn badge(state: State) -> Html {
    html! { span class={ "state " (state.name()) } { (label(state)) } }
}

fn seconds(from: DateTime<Utc>, to: DateTime<Utc>) -> f64 {
    (to - from).as_seconds_f64()
}

fn row(now: DateTime<Utc>, jobs: &str, job: &JobView) -> Html {
    html! { tr {
        td { a href={ (jobs) (job.id) } { "#" (job.id) " " (job.name) } small { (job.queue) } }
        td { (badge(job.state)) }
        td.data { code { (json::line(&job.data)) } @if let Some(error) = &job.error { small.error { (error) } } }
        td { (job.locked_by.as_deref().unwrap_or("–")) }
        td.number { (job.attempts) }
        td.number { @match (job.state, job.taken_at, job.finished_at) {
            (State::Active, Some(taken), _) => { "runs " (long(seconds(taken, now))) }
            (_, Some(taken), Some(ended)) => { "ran " (long(seconds(taken, ended))) small { (ago(ended, now)) } }
            (_, None, Some(ended)) => { (ago(ended, now)) }
            _ => { "waits " (long(seconds(job.added_at, now))) }
        } }
    } }
}

/// The page of one job. `None`: no job has this number.
pub async fn job(db: &mut PgConnection, id: i64) -> sqlx::Result<Option<Html>> {
    let Some(job) = view::job(db, id).await? else { return Ok(None) };
    let now = Utc::now();
    let fact = |label: &str, value: Html| html! { div { dt { (label) } dd { (value) } } };
    Ok(Some(html! { div.board {
        h1 { "#" (job.id) " " (job.name) " " (badge(job.state)) }
        dl.facts {
            (fact("Queue", html! { (job.queue) }))
            (fact("Key", html! { code { (job.key) } }))
            (fact("Group", html! { code { (job.group) } }))
            (fact("Priority", html! { (job.priority) }))
            (fact("Attempts", html! { (job.attempts) }))
            (fact("Worker", html! { (job.locked_by.as_deref().unwrap_or("–")) }))
            (fact("Added", html! { (moment(job.added_at)) small { (ago(job.added_at, now)) } }))
            @if let Some(taken) = job.taken_at {
                (fact("Taken", html! { (moment(taken)) small { "after " (long(seconds(job.added_at, taken))) } }))
            }
            @if let Some(ended) = job.finished_at {
                (fact("Ended", html! { (moment(ended)) @if let Some(taken) = job.taken_at { small { "ran " (long(seconds(taken, ended))) } } }))
            } @else if let Some(until) = job.locked_until.filter(|_| job.state == State::Active) {
                (fact("Locked until", html! { (moment(until)) }))
            }
        }
        @if let Some(error) = &job.error { h2 { "Error" } pre.error { (error) } }
        h2 { "Data" } (json::tree(&job.data))
        @if let Some(result) = &job.result { h2 { "Result" } (json::tree(result)) }
    } }))
}

/// 12,345
fn thousands(number: i64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

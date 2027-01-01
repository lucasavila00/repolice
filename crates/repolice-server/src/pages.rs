//! The pages: the queue, the consent of an MCP client, and a page that says one thing.

use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse as _, Response};
use chrono::Utc;
use maud::{DOCTYPE, Html, html};

use crate::answer::Failure;
use crate::checks::{self, Answer, Outcome, Row};
use crate::paths::{AUTHORIZE, MCP};

use crate::server::Server;
use crate::sign_in::Renewed;

const STYLE: Html = Html::from_already_escaped_const(include_str!("style.css"));

/// What a client asks of the person on the consent page.
pub struct Asks {
    pub client: String,
    pub redirect_host: String,
    /// Whether the client is on the computer of the person.
    pub local: bool,
    pub handle: String,
}

fn page(title: &str, content: &Html) -> Response {
    let page = html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { (title) }
                style { (STYLE) }
            }
            body { (content) }
        }
    };
    ([("content-type", "text/html; charset=utf-8")], page.into_string()).into_response()
}

/// A page that says `text`.
pub fn say(status: StatusCode, text: &str) -> Response {
    let content = html! { main { h1 { "repolice" } p { (text) } p { a href="/" { "Home" } } } };
    (status, page("repolice", &content)).into_response()
}

pub fn consent(asks: &Asks) -> Response {
    let Asks { client, redirect_host, local, handle } = asks;
    page(
        "Allow an app · repolice",
        &html! { main {
            h1 { "Allow " (client) "?" }
            p { "It can take tasks of the queue and answer them, with your name." }
            p.quiet {
                "It gets the access at " (redirect_host) @if *local { ", on this computer" } "."
            }
            form method="post" action=(AUTHORIZE) {
                input type="hidden" name="handle" value=(handle);
                button name="decision" value="allow" { "Allow" }
                " "
                button.second name="decision" value="deny" { "Deny" }
            }
        } },
    )
}

/// `/`: the queue, for a person who signed in.
pub async fn home(
    State(server): State<Arc<Server>>,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    let person = match server.person(&headers).await? {
        Renewed::Signed(person) => person,
        Renewed::Ended => {
            let content = html! { main {
                h1 { "repolice" }
                p { "A linter whose rules are free-form text. AIs take its checks from this queue." }
                p { a.button href="/login" { "Sign in" } }
            } };
            return Ok(page("repolice", &content));
        }
        Renewed::Unavailable => {
            return Ok(say(StatusCode::SERVICE_UNAVAILABLE, &server.try_again().to_string()));
        }
    };
    let rows = checks::newest(&server.database).await?;
    let mcp = format!("{}{MCP}", server.config.app_url.url);
    let content = html! {
        header {
            strong { "repolice" }
            form method="post" action="/sign-out" {
                span.quiet { (person.email) } " "
                button.second { "Sign out" }
            }
        }
        main {
            h1 { "The queue" }
            @if rows.is_empty() {
                p { "The queue has no tasks yet." }
            } @else {
                table {
                    thead { tr { th { "Task" } th { "Rule" } th { "Package" } th { "State" } } }
                    tbody { @for row in &rows { (task(row)) } }
                }
            }
            h2 { "Connect an AI" }
            h3 { "Claude Code" }
            pre { "claude mcp add --scope user --transport http repolice " (mcp) }
            p { "Then run " code { "/mcp" } " in Claude Code, and sign in." }
            h3 { "OpenCode" }
            pre { "opencode mcp add --global --url " (mcp) " repolice\nopencode mcp auth repolice" }
            p { "The second command opens the sign-in in your browser." }
            h2 { "Use it" }
            p { "Say to your AI, in a checkout of the repository:" }
            ul {
                li { "“Push the checks of this repository to repolice.”" }
                li { "“Do the suspect tasks of repolice until the queue is empty, each one in its own new subagent.” A cheap model is enough." }
                li { "“Do the review tasks of repolice until the queue is empty, each one in its own new subagent.” Use a strong model." }
            }
        }
    };
    Ok(page("The queue · repolice", &content))
}

fn task(Row { job, task, answer }: &Row) -> Html {
    let now = Utc::now();
    html! { tr {
        td { (job.name) " " span.quiet { "#" (job.id) " " (job.queue) } }
        td { (task.check.rule) }
        td { (task.check.package) }
        td {
            @match (answer, &job.locked_by, job.locked_until) {
                (Some(Answer::Places(places)), ..) => { "done: " (places.len()) " places" }
                (Some(Answer::Outcomes(outcomes)), ..) => { ul { @for outcome in outcomes {
                    li { (ended(outcome)) }
                } } }
                _ if job.finished_at.is_some() => { strong { "failed" } }
                (None, Some(person), Some(until)) if until > now => {
                    "taken by " (person) " " span.quiet { "until " (until.format("%Y-%m-%d %H:%M UTC")) }
                }
                _ => { "waiting" @if !task.places.is_empty() { ": " (task.places.len()) " places" } }
            }
            @if let Some(error) = &job.error { p.quiet { "The last attempt: " (error) } }
        }
    } }
}

fn ended(outcome: &Outcome) -> Html {
    match outcome {
        // `done` takes only https links.
        Outcome::PullRequest(link) => html! { "pull request " a href=(link) { (link) } },
        Outcome::Issue(link) => html! { "issue " a href=(link) { (link) } },
        Outcome::Wrong(why) => html! { strong { "wrong: " } (why) },
    }
}

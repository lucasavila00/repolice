//! The pages: the board of `job-queue-board`, how to connect an AI, the consent of an MCP client, and a page that says one thing.

use std::sync::Arc;

use axum::Form;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse as _, Response};
use job_queue_board::{Look, Pause};
use maud::{DOCTYPE, Html, html};

use crate::answer::{Failure, found};
use crate::paths::{AUTHORIZE, MCP};

use crate::server::Server;
use crate::sign_in::{Person, Renewed};

const BOARD: Html = Html::from_already_escaped_const(job_queue_board::STYLE);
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
                style { (STYLE) (BOARD) }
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

/// The person of a page, or the page that they get first.
async fn signed(
    server: &Arc<Server>,
    headers: &HeaderMap,
) -> Result<Result<Person, Response>, Failure> {
    Ok(match server.person(headers).await? {
        Renewed::Signed(person) => Ok(person),
        Renewed::Ended => {
            let content = html! { main {
                h1 { "repolice" }
                p { "A linter whose rules are free-form text. AIs take its checks from this queue." }
                p { a.button href="/login" { "Sign in" } }
            } };
            Err(page("repolice", &content))
        }
        Renewed::Unavailable => {
            Err(say(StatusCode::SERVICE_UNAVAILABLE, &server.try_again().to_string()))
        }
    })
}

fn inside(title: &str, person: &Person, content: &Html) -> Response {
    page(
        &format!("{title} · repolice"),
        &html! {
            header {
                nav { strong { "repolice" } a href="/" { "Queue" } a href="/connect" { "Connect an AI" } }
                form method="post" action="/sign-out" {
                    span.quiet { (person.email) } " "
                    button.second { "Sign out" }
                }
            }
            main { (content) }
        },
    )
}

/// `/`: the queue.
pub async fn home(
    State(server): State<Arc<Server>>,
    Query(look): Query<Look>,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    let person = match signed(&server, &headers).await? {
        Ok(person) => person,
        Err(page) => return Ok(page),
    };
    let board =
        job_queue_board::board(&mut *server.database.acquire().await?, "/jobs/", "/pause", &look)
            .await?;
    Ok(inside("Queue", &person, &board))
}

/// `/pause`: stops or starts a queue. It is the only control of a person: ADR 1. The cookie of the sign-in is `SameSite=Lax`, so a
/// page of another site cannot send this form.
pub async fn pause(
    State(server): State<Arc<Server>>,
    headers: HeaderMap,
    Form(Pause { queue, stop, back }): Form<Pause>,
) -> Result<Response, Failure> {
    if let Err(page) = signed(&server, &headers).await? {
        return Ok(page);
    }
    let db = &mut *server.database.acquire().await?;
    if stop {
        job_queue::pause_queue(db, &queue).await?;
    } else {
        job_queue::resume_queue(db, &queue).await?;
    }
    // Only a query string: the browser stays on this page.
    found(&format!("/?{}", back.trim_start_matches(['?', '/'])))
}

/// `/jobs/<number>`: a job of the queue.
pub async fn job(
    State(server): State<Arc<Server>>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    let person = match signed(&server, &headers).await? {
        Ok(person) => person,
        Err(page) => return Ok(page),
    };
    let job = job_queue_board::job(&mut *server.database.acquire().await?, id).await?;
    Ok(match job {
        Some(job) => inside(&format!("#{id}"), &person, &job),
        None => say(StatusCode::NOT_FOUND, "No job has this number."),
    })
}

/// `/connect`: how an AI uses the queue.
pub async fn connect(
    State(server): State<Arc<Server>>,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    let person = match signed(&server, &headers).await? {
        Ok(person) => person,
        Err(page) => return Ok(page),
    };
    let mcp = format!("{}{MCP}", server.config.app_url.url);
    let content = html! {
        h1 { "Connect an AI" }
            h2 { "Claude Code" }
            pre { "claude mcp add --scope user --transport http repolice " (mcp) }
            p { "Then run " code { "/mcp" } " in Claude Code, and sign in." }
            h2 { "OpenCode" }
            pre { "opencode mcp add --global --url " (mcp) " repolice\nopencode mcp auth repolice" }
            p { "The second command opens the sign-in in your browser." }
            h2 { "Use it" }
            p { "Say to your AI, in a checkout of the repository:" }
            ul {
                li { "“Push the checks of this repository to repolice.”" }
                li { "“Do the suspect tasks of repolice until the queue is empty, each one in its own new subagent.” A cheap model is enough." }
                li { "“Do the review tasks of repolice until the queue is empty, each one in its own new subagent.” Use a strong model." }
            }
    };
    Ok(inside("Connect an AI", &person, &content))
}

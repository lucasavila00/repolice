//! # What it is
//!
//! The server of repolice: its tasks, in the queue of the crate `job-queue`. An AI takes the next task through MCP, does it in its own way, and gives
//! the answer back. A person signs in with the OIDC issuer of the install, and sees the queue on one page.
//!
//! # What it refuses
//!
//! - **The code of a repository.** The server has no git. `repolice push` finds the checks, and sends the hashes.
//! - **A correction.** It ends at a checked report. Only a new review closes one, or a push in which its package or its rule is gone.
//! - **A model.** It starts no AI, and knows nothing of credits or cost.
//!
//! # What it exports
//!
//! | MCP tool | What it does |
//! | --- | --- |
//! | `push` | It gives a command, `repolice push <url>`, which finds the checks in a checkout and sends them here. The URL works for five minutes. The same check never comes two times, and a new check takes the place of an older one that waits. When a rule or a package is not there now, its tasks that wait go away, and its open reports close. A package that did not change for three hours gets one full check after the checks of its changes |
//! | `take` | It gives the next task of a repository and its prompt. A `suspect` task is about what changed in the package after its last check. It is about the full package when this text of the rule has no check before. Nobody else gets it for two hours |
//! | `done` | It checks the form of the answer and saves it. The places of a `suspect` task become reports, and the open reports of this rule and package become a `review` task, which two AIs do. The reports on which the two do not agree become a `decide` task, for a strong model. A report that was wrong comes back only when it is found again and the text of its rule changed. The answer of a task whose rule or package changed is saved too, and the newer task checks it again |
//! | `fail` | It gives a task back with the reason, for another AI. After three attempts, the task ends |
//! | `release` | It puts the task of a cancelled agent back in the queue, by its number. The old ticket stops, and this is no failure |
//! | `reports` | It lists the checked reports that are open |
//!
//! | Path | Who calls it |
//! | --- | --- |
//! | `/`, `/overview`, `/reports`, `/reports/<number>`, `/queue`, `/jobs/<number>`, `/connect` | A person: the pages of `packages/repolice-web`, with Inertia |
//! | `/actions/…` | These pages: a person stops and starts the tasks of a repository, and signs out |
//! | `/app/…` | The browser: the files of the web app |
//! | `/mcp` | An AI, with a token of this server |
//! | `/push/<key>` | `repolice push`, with the URL of the tool `push` |
//! | `/register`, `/authorize`, `/token`, `/.well-known/…` | An MCP client, for its sign-in: this server is its OAuth server |
//! | `/login`, `/callback` | The browser, before and after the sign-in at the issuer |
//! | `/health` | A probe |
//!
//! The sign-in comes from `aula-cloud-bff` of <https://github.com/lucasavila00/aula>.
//!
//! # Run it
//!
//! `docker compose up` at the root of this repository starts it with Postgres and Keycloak. `compose.yaml` has each variable of
//! the environment.
//!
//! The web framework is `aula-inertia`, of the same repository. `src/pages.rs` declares each page and action, with its types. After a
//! change there, run `./contract.sh` at the root of this repository: it writes the types for the browser.
//!
//! The tests need the Postgres of `compose.yaml`, and its URL in `DATABASE_URL`. After a change of a query or a table, run
//! `./queries.sh` at the root of this repository: it writes `.sqlx`, which a build with no database reads.

mod answer;
mod checks;
mod config;
mod issuer;
mod mcp;
mod oauth;
mod pages;
mod paths;
mod push;
mod reports;
mod sealed;
mod secrets;
mod server;
mod session;
mod sign_in;
#[cfg(test)]
mod tests;
mod web_app;

use std::process::ExitCode;

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};

use crate::answer::Failure;
use crate::config::{Config, variable};
use crate::server::{Server, router};
use crate::web_app::WebApp;

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("repolice-server: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Failure> {
    let config = Config::read()?;
    let database: PgConnectOptions = variable("DATABASE_URL")?.parse()?;
    let database = PgPoolOptions::new().connect_with(database).await?;
    job_queue::migrate(&database).await?;
    sqlx::migrate!().run(&database).await?;
    let web_app = WebApp::read(&config.web_app)?;
    let server = Server::new(config, web_app, database)?;
    let listener = TcpListener::bind(("0.0.0.0", 8787)).await?;
    println!("repolice is ready at {}", server.config.app_url.url);
    let (mut stop, mut interrupt) =
        (signal(SignalKind::terminate())?, signal(SignalKind::interrupt())?);
    axum::serve(listener, router(&server))
        .with_graceful_shutdown(async move {
            tokio::select! { _ = stop.recv() => {}, _ = interrupt.recv() => {} }
        })
        .await?;
    Ok(())
}

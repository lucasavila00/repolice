//! # What it is
//!
//! The server of repolice: a queue of tasks in Postgres. An AI takes the next task through MCP, does it in its own way, and gives
//! the answer back. A person signs in with the OIDC issuer of the install, and sees the queue on one page.
//!
//! # What it refuses
//!
//! - **The code of a repository.** The server has no git. Who pushes finds what changed, and sends the hashes.
//! - **A model.** It starts no AI, and knows nothing of credits or cost.
//!
//! # What it exports
//!
//! | MCP tool | What it does |
//! | --- | --- |
//! | `push` | It adds checks: a rule and a package, with their hashes of git. The same check never comes two times |
//! | `take` | It gives the next task of a repository and its prompt. Nobody else gets it for two hours |
//! | `done` | It checks the form of the answer and saves it. The places of a `suspect` task become a `review` task |
//!
//! After a wrong place, `take` gives no more tasks of that text of the rule.
//!
//! | Path | Who calls it |
//! | --- | --- |
//! | `/` | A person |
//! | `/mcp` | An AI, with a token of this server |
//! | `/register`, `/authorize`, `/token`, `/.well-known/…` | An MCP client, for its sign-in: this server is its OAuth server |
//! | `/login`, `/callback`, `/sign-out` | The browser, before and after the sign-in at the issuer |
//! | `/health` | A probe |
//!
//! The sign-in comes from `aula-cloud-bff` of <https://github.com/lucasavila00/aula>.
//!
//! # Run it
//!
//! `docker compose up` at the root of this repository starts it with Postgres and Keycloak. `compose.yaml` has each variable of
//! the environment.
//!
//! The tests need the Postgres of `compose.yaml`, and its URL in `DATABASE_URL`. After a change of a query, run
//! `mkdir -p .sqlx && touch src/main.rs && SQLX_OFFLINE_DIR=$PWD/.sqlx cargo check --all-targets` in this folder, and commit `.sqlx`:
//! a build with no database reads it.

mod answer;
mod config;
mod issuer;
mod mcp;
mod oauth;
mod pages;
mod paths;
mod queue;
mod sealed;
mod secrets;
mod server;
mod session;
mod sign_in;
#[cfg(test)]
mod tests;

use std::process::ExitCode;

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};

use crate::answer::Failure;
use crate::config::{Config, variable};
use crate::server::{Server, router};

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
    sqlx::migrate!().run(&database).await?;
    let server = Server::new(config, database)?;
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

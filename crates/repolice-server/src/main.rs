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
//! | `push` | It gives a command, `repolice push --full-after-hours <hours> <url>`, which finds the checks in a checkout and sends them here. The URL works for five minutes. A check is a rule and a package, a row of the table `checks`. When the rule or the package changed, the check needs a new look. When one of them is not there now, the check goes away, and its open reports close. A package that did not change for the hours of `--full-after-hours` gets a full look after the look at its changes |
//! | `take` | It gives the next task of a repository and its prompt, for the model of the AI. First the `review` and `decide` tasks that wait, at the newest commit. With none, it makes a `suspect` task, for a check that waits for this look. A model of the list for hints gets a `hint` task: the same search, at the check with the fewest looks that this model did not look at. A look is about what changed in the package after the last look of this model. It is about the full package when this model never looked at it with this text of the rule. Nobody else gets the task for two hours. It refuses a model that is not registered, and a kind that the model cannot do |
//! | `done` | It checks the form of the answer and saves it. The places of a `suspect` or a `hint` task become reports. After the `suspect` task, the initial reports of this rule and package become a `review` task, and then a second one for another model. This task has a checked report only when a look at the full package did not find it again, or when a look at a change says that the change touches it. It has no report that is in an open `review` or `decide` task. This `review` task goes on after a push and after a new look. A hint moves nothing: its places wait for this review, and when it comes later, its new places have a review of their own. A `right` outcome has a level, which says who gets a wrong result: `user`, `conflict` or `later`. Two reviews with different levels agree, and the higher level counts. The reports on which the two reviews do not agree become a `decide` task. A report that was wrong comes back only when it is found again and the text of its rule changed. When the rule or the package changed during a look, its places are saved and the look does not count |
//! | `fail` | It ends the work on a task with the reason. A `suspect` or a `hint` task ends, and its check still needs the look. The same model gets this check after all the others, and after three failures not before its code changes. Another task is for another AI, and ends after three attempts |
//! | `release` | It frees the task of a cancelled agent, by its number. The old ticket stops, and this is no failure |
//! | `reports` | With no package: how many checked reports are open in each package, of which levels and of which rules. The package with the most of the level `user` is first. With a package: these reports in the order of their level, each with its number, in parts of about 40 KB |
//! | `waiting` | For a program that starts agents, such as `repolice-worker`: how many tasks `take` can give to a model now, for each kind that the model can do. The answer is JSON |
//!
//! | Path | Who calls it |
//! | --- | --- |
//! | `/`, `/overview`, `/reports`, `/reports/<number>`, `/queue`, `/jobs/<number>`, `/activity`, `/connect` | A person: the pages of `packages/repolice-web`, with Inertia |
//! | `/actions/…` | These pages: a person stops and starts the tasks of a repository, and signs out |
//! | `/app/…` | The browser: the files of the web app |
//! | `/mcp` | An AI, with a token of this server |
//! | `/push/<key>` | `repolice push`, with the URL of the tool `push` |
//! | `/register`, `/authorize`, `/token`, `/.well-known/…` | An MCP client, for its sign-in: this server is its OAuth server |
//! | `/login`, `/callback` | The browser, before and after the sign-in at the issuer |
//! | `/health` | A probe |
//!
//! The page `/activity` shows each call of a tool and each upload of `repolice push`, also those that failed. The tools
//! `reports` and `waiting` are not there: they change nothing. The log never has a ticket, a token or the URL of `push`.
//!
//! The sign-in comes from `aula-cloud-bff` of <https://github.com/lucasavila00/aula>.
//!
//! # Run it
//!
//! `docker compose up` at the root of this repository starts it with Postgres and Keycloak. `compose.yaml` has each variable of
//! the environment.
//!
//! Four variables say which models can do which kind of task: `HINT_MODELS`, `SUSPECT_MODELS`, `REVIEW_MODELS` and `DECIDE_MODELS`.
//! Each one is a list of exact names, in lower case, with commas between them. A list permits only its own kind, and a model that is
//! in no list gets no task. `REVIEW_MODELS` has two or more, because two different models
//! do the two reviews. The server does not start when a list is missing or has a mistake.
//!
//! The web framework is `aula-inertia`, of the same repository. `src/pages.rs` declares each page and action, with its types. After a
//! change there, run `./contract.sh` at the root of this repository: it writes the types for the browser.
//!
//! The tests need the Postgres of `compose.yaml`, and its URL in `DATABASE_URL`. After a change of a query or a table, run
//! `./queries.sh` at the root of this repository: it writes `.sqlx`, which a build with no database reads.

mod activity;
mod answer;
mod checked;
mod checks;
mod config;
mod issuer;
mod mcp;
mod models;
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

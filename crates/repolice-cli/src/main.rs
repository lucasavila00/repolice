//! # What it is
//!
//! The program `repolice`. It finds the checks of the repository of the current folder, and sends them to the queue of
//! `repolice-server`.
//!
//! # What it refuses
//!
//! - **The tasks.** An AI takes them and answers them through MCP.
//! - **A sign-in.** The MCP tool `push` of the server gives a URL that works for five minutes.
//!
//! # What it exports
//!
//! It is a program, so it exports no Rust.
//!
//! | Command | What it does |
//! | --- | --- |
//! | `repolice push <url>` | It sends each rule and package of the last commit, with their hashes of git, and prints how many are new |
//!
//! It refuses a rule or a package with changes that are not in a commit, and a commit that no remote has.

use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use repolice_git::Repo;

const USAGE: &str =
    "Use this command: repolice push <url>. The MCP tool push of the server gives the URL.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        ["push", url] => push(url),
        _ => Err(USAGE.to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// Sends the checks of the last commit to `url`, which the MCP tool `push` of the server gave.
fn push(url: &str) -> Result<(), String> {
    let repo = Repo::open(Path::new("."))?;
    repo.check_pushed()?;
    let agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .new_agent();
    let failed = |error: ureq::Error| format!("Cannot send the checks to the server: {error}.");
    let mut answer = agent.post(url).send_json(repo.checks()?).map_err(failed)?;
    let text = answer.body_mut().read_to_string().map_err(failed)?;
    if !answer.status().is_success() {
        return Err(text.trim_end().to_owned());
    }
    println!("{}", text.trim_end());
    Ok(())
}

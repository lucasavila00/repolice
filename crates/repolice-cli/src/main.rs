//! # What it is
//!
//! The program `repolice`. It finds the checks of the repository of the current folder, and sends them to the queue of
//! `repolice-server`. It can also do the tasks of a queue with a model, when no other AI does them.
//!
//! # What it refuses
//!
//! - **To know the tasks.** An AI takes them and answers them through MCP. `repolice work` is the harness of such an AI
//!   ([`repolice-worker`](../repolice-worker/README.md)).
//! - **A sign-in for `push`.** The MCP tool `push` of the server gives a URL that works for five minutes.
//!
//! # What it exports
//!
//! It is a program, so it exports no Rust.
//!
//! | Command | What it does |
//! | --- | --- |
//! | `repolice lint` | It says what in `repolice.json` wastes work, such as a package that is too small for a task of its own. It sends nothing. With a warning, it fails |
//! | `repolice push --full-after-hours <hours> [--skip-test-changes=<true\|false>] <url>` | It sends each rule and package of the last commit, with their hashes of git, and prints how many need a new look. A package that did not change for these hours gets a full look after the look at its changes. The number has no default, because each full look costs money. A change of only tests needs no new look, but with `--skip-test-changes=false` it does |
//! | `repolice login` | It signs in to the server with the browser, for `repolice work` |
//! | `repolice work <owner>/<name> --kind <kind> --model <model>` | It starts an agent with this model for each task of this kind that waits |
//!
//! | Option of `work` | What it is | With no option |
//! | --- | --- | --- |
//! | `--tasks <number>` | The most agents | 1 |
//! | `--at-once <number>` | The most agents at the same time | 1 |
//! | `--message <text>` | The first message of each agent | It says to take one time, and to do what it gets |
//! | `--api <url>` | The chat API of the provider | Vercel AI Gateway |
//! | `--key <file>` | The file with the key of the API | `~/.config/repolice/vercel-key` |
//! | `--server <url>` | The MCP server, also for `login` | `https://repolice.lucasavila.com/mcp` |
//!
//! `push` refuses a rule or a package with changes that are not in a commit, and a commit that no remote has.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use repolice_core::{Pair, Push};
use repolice_git::Repo;
use repolice_worker::{Work, login, work};

/// A package or a batch with fewer lines is no good unit of work: the prompt and the rule cost more than its code.
const FEWEST_LINES: usize = 1500;

const USAGE: &str = "Use one of these commands: repolice lint, or repolice push --full-after-hours <hours> [--skip-test-changes=<true|false>] <url>. The MCP tool push of the server gives the URL. A package \
     that did not change for these hours gets a look at all its code, after the look at its changes. \
     A change of only tests needs no new look: with --skip-test-changes=false, it needs one. \
     To do tasks with a model: repolice login, and then repolice work <owner>/<name> --kind <kind> --model <model> [--tasks <number>] [--at-once <number>].";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        ["lint"] => lint(),
        ["login"] => login(None),
        ["login", "--server", server] => login(Some(server)),
        ["work", repository, ref options @ ..] => start(repository, options),
        ["push", "--full-after-hours", hours, ref option @ .., url] => {
            match (hours.parse(), option) {
                (Ok(hours), [] | ["--skip-test-changes=true"]) => push(hours, true, url),
                (Ok(hours), ["--skip-test-changes=false"]) => push(hours, false, url),
                (Err(_), _) => Err(format!("{hours} is not a number of hours. {USAGE}")),
                _ => Err(USAGE.to_owned()),
            }
        }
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

/// Reads the options of `repolice work`, and starts it.
fn start(repository: &str, options: &[&str]) -> Result<(), String> {
    let (mut kind, mut model) = (None, None);
    let mut all = Work {
        repository,
        kind: "",
        model: "",
        tasks: 1,
        at_once: 1,
        message: None,
        api: None,
        key: None,
        server: None,
    };
    let (options, rest) = options.as_chunks();
    if let [option] = rest {
        return Err(format!("{option} has no value. {USAGE}"));
    }
    for &[option, value] in options {
        let number = || match value.parse() {
            Ok(number) if number > 0 => Ok(number),
            _ => Err(format!("{option} needs a number that is 1 or more.")),
        };
        match option {
            "--kind" => kind = Some(value),
            "--model" => model = Some(value),
            "--tasks" => all.tasks = number()?,
            "--at-once" => all.at_once = number()?,
            "--message" => all.message = Some(value),
            "--api" => all.api = Some(value),
            "--key" => all.key = Some(Path::new(value)),
            "--server" => all.server = Some(value),
            _ => return Err(format!("There is no option {option}. {USAGE}")),
        }
    }
    let (Some(kind), Some(model)) = (kind, model) else { return Err(USAGE.to_owned()) };
    work(&Work { kind, model, ..all })
}

/// Says what in `repolice.json` wastes work.
fn lint() -> Result<(), String> {
    let repo = Repo::open(Path::new("."))?;
    let (sizes, checks) = (repo.sizes()?, repo.pairs()?);
    let small: Vec<_> = sizes.iter().filter(|(_, lines)| **lines < FEWEST_LINES).collect();
    for (name, lines) in &small {
        println!(
            "waste-of-work: {name} has {lines} lines, and a task needs {FEWEST_LINES} or more. Put it in `batching` \
             in repolice.json with other small packages, or exclude it."
        );
    }
    println!(
        "A full check has {} looks. An AI gets them in {} parts.",
        checks.len(),
        checks
            .iter()
            .map(|Pair { rule, package }| repo.batching().of(rule, &package.0))
            .collect::<BTreeSet<_>>()
            .len()
    );
    match small.len() {
        0 => Ok(()),
        count => Err(format!("Warnings: {count}.")),
    }
}

/// Sends the checks of the last commit to `url`, which the MCP tool `push` of the server gave.
fn push(full_after_hours: u16, skip_test_changes: bool, url: &str) -> Result<(), String> {
    let repo = Repo::open(Path::new("."))?;
    repo.check_pushed()?;
    let agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .new_agent();
    let failed = |error: ureq::Error| format!("Cannot send the checks to the server: {error}.");
    let (checks, product_hashes) = (repo.checks()?, repo.product_hashes()?);
    let batching = repo.batching().clone();
    let mut answer = agent
        .post(url)
        .send_json(Push { full_after_hours, skip_test_changes, product_hashes, batching, checks })
        .map_err(failed)?;
    let text = answer.body_mut().read_to_string().map_err(failed)?;
    if !answer.status().is_success() {
        return Err(text.trim_end().to_owned());
    }
    println!("{}", text.trim_end());
    Ok(())
}

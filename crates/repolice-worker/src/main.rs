//! # What it is
//!
//! The program `repolice-worker`. It is a small harness: a model of a provider, a shell that only reads, and the MCP server of repolice.
//! The model itself calls the tools `take`, `done` and `fail` of the server, as each other AI does.
//!
//! # What it refuses
//!
//! - **To know what the work is.** The first message and the server say it. The program passes the calls on, and changes nothing in them.
//! - **A real shell.** The commands are the real programs in a sandbox, over the files of git in memory
//!   ([ADR 4](https://github.com/lucasavila00/repolice/blob/main/docs/adr/4-the-shell-of-the-worker.md)). No command can change a file or
//!   use the network.
//! - **To give a task back.** After Ctrl-C or an error, the lock of the server ends after two hours.
//!
//! # What it exports
//!
//! It is a program, so it exports no Rust.
//!
//! | Command | What it does |
//! | --- | --- |
//! | `repolice-worker login` | It signs in to the server with the browser, and keeps the sign-in in `~/.config/repolice/worker.json` |
//! | `repolice-worker run <owner>/<name> --model <model> --kind <kind>` | It runs one conversation about this repository of GitHub |
//!
//! The options of `run`:
//!
//! | Option | What it is | With no option |
//! | --- | --- | --- |
//! | `--times <number>` | How many conversations. It stops before when one ends with a line that starts with `NO` or `REFUSED` | 1 |
//! | `--at-once <number>` | How many of them at the same time | 1 |
//! | `--message <text>` | The first message, in place of the one that uses `--kind` | `src/first-message.md` |
//! | `--api <url>` | The chat API of the provider | Vercel AI Gateway |
//! | `--key <file>` | The file with the key of the API | `~/.config/repolice/vercel-key` |
//! | `--programs <folder>` | The programs of the shell, from [wasi-programs](https://github.com/lucasavila00/wasi-programs) | `~/.local/share/repolice/programs` |
//! | `--server <url>` | The MCP server, also for `login` | `https://repolice.lucasavila.com/mcp` |
//!
//! The clones and the sessions are in `~/.local/share/repolice`. A session has one line of JSON for each message.

mod model;
mod origin;
mod server;
mod shell;
mod talk;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::task::JoinSet;

use self::model::Model;
use self::origin::Origin;
use self::server::Server;
use self::shell::{Programs, Shell};
use self::talk::{Limits, Talk};

const USAGE: &str = "Use one of these commands: repolice-worker login, or repolice-worker run <owner>/<name> --model <model> --kind <kind> [--times <number>] \
     [--at-once <number>]. The README has the other options.";
const SERVER: &str = "https://repolice.lucasavila.com/mcp";
const API: &str = "https://ai-gateway.vercel.sh/v1/chat/completions";
const FIRST: &str = include_str!("first-message.md");
const LIMITS: Limits = Limits { steps: 150, context: 1_000_000 };
const OPTIONS: [&str; 9] = [
    "--model",
    "--kind",
    "--message",
    "--times",
    "--at-once",
    "--api",
    "--key",
    "--programs",
    "--server",
];

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match start(&args).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn start(args: &[String]) -> Result<(), String> {
    let home = PathBuf::from(std::env::var_os("HOME").ok_or("There is no HOME.")?);
    let (config, data) = (home.join(".config/repolice"), home.join(".local/share/repolice"));
    let signed_in = config.join("worker.json");
    let (words, options) = options(args)?;
    let option = |name: &str| options.get(name).copied();
    let url = option("--server").unwrap_or(SERVER);
    match words[..] {
        ["login"] => {
            server::sign_in(url, &signed_in).await?;
            println!("You are signed in.");
            Ok(())
        }
        ["run", repository] if is_repository(repository) => {
            let model = option("--model").ok_or(USAGE)?;
            let first = match (option("--message"), option("--kind")) {
                (Some(message), None) => message.to_owned(),
                (None, Some(kind)) => FIRST
                    .replace("{repository}", repository)
                    .replace("{kind}", kind)
                    .replace("{model}", model),
                _ => return Err(USAGE.to_owned()),
            };
            let number = |name: &str| match option(name).map_or(Ok(1), str::parse::<usize>) {
                Ok(number) if number > 0 => Ok(number),
                _ => Err(format!("{name} needs a number that is 1 or more.")),
            };
            let (times, at_once) = (number("--times")?, number("--at-once")?);
            let path = |name: &str, other: PathBuf| option(name).map_or(other, PathBuf::from);
            let key = path("--key", config.join("vercel-key"));
            let key = fs::read_to_string(&key)
                .map_err(|error| format!("Cannot read {}: {error}.", key.display()))?;
            let server = Server::open(url, &signed_in).await?;
            let programs = path("--programs", data.join("programs"));
            let programs = Programs::load(&programs, &data.join("compiled"), at_once as u32)
                .map_err(|error| format!("Cannot load the programs of the shell: {error:#}."))?;
            let origin = Origin::open(
                &format!("https://github.com/{repository}"),
                &data.join("clones").join(format!("{repository}.git")),
            )?;
            let run = Run {
                model: Model::new(option("--api").unwrap_or(API), &key, model)?,
                server,
                programs,
                origin,
                limits: LIMITS,
            };
            run.start(&first, times, at_once, &data.join("sessions")).await
        }
        _ => Err(USAGE.to_owned()),
    }
}

/// The words, and the options with their values.
fn options(args: &[String]) -> Result<(Vec<&str>, BTreeMap<&str, &str>), String> {
    let (mut words, mut options) = (vec![], BTreeMap::new());
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        if !arg.starts_with("--") {
            words.push(arg);
        } else if OPTIONS.contains(&arg) {
            options.insert(arg, args.next().ok_or_else(|| format!("{arg} needs a value."))?);
        } else {
            return Err(format!("There is no option {arg}. {USAGE}"));
        }
    }
    Ok((words, options))
}

/// `<owner>/<name>`, which is also the path of a folder.
fn is_repository(text: &str) -> bool {
    let is_name = |name: &str| {
        !name.starts_with(['.', '-'])
            && !name.is_empty()
            && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
    };
    text.split_once('/').is_some_and(|(owner, name)| is_name(owner) && is_name(name))
}

/// What all the conversations use.
struct Run {
    model: Model,
    server: Server,
    programs: Programs,
    origin: Origin,
    limits: Limits,
}

impl Run {
    /// Runs `times` conversations, `at_once` at the same time. An error, or a last line that says that there is no work, starts no more.
    async fn start(
        self,
        first: &str,
        times: usize,
        at_once: usize,
        sessions: &Path,
    ) -> Result<(), String> {
        fs::create_dir_all(sessions)
            .map_err(|error| format!("Cannot make {}: {error}.", sessions.display()))?;
        let people = Arc::new(self.origin.people()?);
        let (model, server) = (Arc::new(self.model), Arc::new(self.server));
        let (programs, origin) = (Arc::new(self.programs), Arc::new(self.origin));
        let time = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs());
        let started = Arc::new(AtomicUsize::new(0));
        let mut lines = JoinSet::new();
        for _ in 0..at_once.min(times) {
            let (model, server, people) = (model.clone(), server.clone(), people.clone());
            let (programs, origin, started) = (programs.clone(), origin.clone(), started.clone());
            let (first, sessions) = (first.to_owned(), sessions.to_owned());
            lines.spawn(async move {
                loop {
                    let number = started.fetch_add(1, Ordering::Relaxed) + 1;
                    if number > times {
                        return Ok(());
                    }
                    let talk = Talk {
                        id: format!("{time}-{number}"),
                        model: model.clone(),
                        server: server.clone(),
                        shell: Arc::new(Shell::open(programs.clone(), origin.clone())?),
                        people: people.clone(),
                        limits: self.limits,
                    };
                    eprintln!(
                        "{number} starts: {}",
                        sessions.join(format!("{}.jsonl", talk.id)).display()
                    );
                    let ended = talk.run(&first, &sessions).await.inspect_err(|_| {
                        started.store(times, Ordering::Relaxed);
                    });
                    let ended = ended.map_err(|error| format!("{number} stopped: {error}"))?;
                    let line = ended.said.lines().last().unwrap_or_default();
                    println!("{number}: {line} ({} steps, {:.4} dollars)", ended.steps, ended.cost);
                    if line.starts_with("NO") || line.starts_with("REFUSED") {
                        started.store(times, Ordering::Relaxed);
                    }
                }
            });
        }
        let mut errors = vec![];
        while let Some(ended) = lines.join_next().await {
            if let Err(error) = ended.map_err(|error| error.to_string()).and_then(|ended| ended) {
                errors.push(error);
            }
        }
        if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
    }
}

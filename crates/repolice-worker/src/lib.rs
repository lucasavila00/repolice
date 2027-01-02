//! # What it is
//!
//! The harness behind `repolice work`: a model of a provider, a shell that only reads, and the MCP server of repolice. It starts an agent
//! for each task that waits. An agent is one new conversation, and its model itself calls the tools `take`, `done` and `fail` of the
//! server, as each other AI does.
//!
//! # What it refuses
//!
//! - **To know what the work is.** The first message and the server say it. The harness passes the calls on, and changes nothing in them.
//! - **To read a text to decide something.** The tool `waiting` of the server says how many tasks there are, and an agent ends when it
//!   calls no more tools. What the model says is only in the file of its session.
//! - **To count exactly.** It can start more agents than there are tasks. An agent that gets no task ends after one or two steps.
//! - **A real shell.** The commands are the real programs of [wasi-programs](https://github.com/lucasavila00/wasi-programs) in a sandbox,
//!   over the files of git in memory
//!   ([ADR 4](https://github.com/lucasavila00/repolice/blob/main/docs/adr/4-the-shell-of-the-worker.md)). No command can change a file or
//!   use the network.
//! - **To give a task back.** After Ctrl-C or an error, the lock of the server ends after two hours.
//!
//! # What it exports
//!
//! | Export | What it does |
//! | --- | --- |
//! | `login` | It signs in to the server with the browser, and keeps the sign-in in `~/.config/repolice/worker.json` |
//! | `Work`, `work` | It starts agents for the tasks of one kind in a repository of GitHub |
//!
//! `work` writes one line of JSON for each agent: how it ended, its steps, tokens, dollars and seconds. It starts no more after an error
//! of the API about the key, the credit or a limit (401, 402, 403, 429), and after three agents in a row that ended with an error.
//!
//! It needs `git`. Each session is a file in `~/.local/share/repolice/sessions`, with one line of JSON for each message. The clones, and
//! what wasmtime compiled, are in `~/.cache/repolice`. The first start compiles the programs of the shell.
//!
//! # Build it
//!
//! The build downloads the release of wasi-programs that `build.rs` names, and the library has it inside. With the archive at a path in
//! the variable `WASI_PROGRAMS`, the build needs no network.

mod model;
mod origin;
mod server;
mod shell;
mod talk;
#[cfg(test)]
mod tests;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;
use tokio::task::JoinSet;

use self::model::Model;
use self::origin::Origin;
use self::server::Server;
use self::shell::{Programs, Shell};
use self::talk::{End, Limits, Talk};

const SERVER: &str = "https://repolice.lucasavila.com/mcp";
const API: &str = "https://ai-gateway.vercel.sh/v1/chat/completions";
const FIRST: &str = include_str!("first-message.md");
const LIMITS: Limits = Limits { steps: 150, context: 1_000_000 };
/// So many agents in a row with an error stop the work.
const MOST_ERRORS: usize = 3;

/// What `work` does.
#[derive(Clone, Copy, Debug)]
pub struct Work<'a> {
    /// `<owner>/<name>` on GitHub.
    pub repository: &'a str,
    /// The kind of the tasks.
    pub kind: &'a str,
    /// The name of the model at the provider.
    pub model: &'a str,
    /// The most agents.
    pub tasks: usize,
    /// The most agents at the same time.
    pub at_once: usize,
    /// The first message of each agent. `None`: `src/first-message.md`.
    pub message: Option<&'a str>,
    /// The URL of the chat API of the provider. `None`: that of Vercel AI Gateway.
    pub api: Option<&'a str>,
    /// The file with the key of the API. `None`: `~/.config/repolice/vercel-key`.
    pub key: Option<&'a Path>,
    /// The URL of the MCP server. `None`: that of repolice.
    pub server: Option<&'a str>,
}

/// Signs in to the MCP server at this URL, with the browser of the person. `None`: the server of repolice.
pub fn login(server: Option<&str>) -> Result<(), String> {
    runtime()?.block_on(server::sign_in(server.unwrap_or(SERVER), &signed_in(&home()?)))
}

/// Starts agents while tasks wait.
pub fn work(work: &Work<'_>) -> Result<(), String> {
    if !is_repository(work.repository) {
        return Err(format!("{} is not <owner>/<name> of a repository.", work.repository));
    }
    runtime()?.block_on(async {
        let home = home()?;
        let key = work.key.map_or_else(|| home.join(".config/repolice/vercel-key"), PathBuf::from);
        let key = fs::read_to_string(&key)
            .map_err(|error| format!("Cannot read {}: {error}.", key.display()))?;
        let model = Model::new(work.api.unwrap_or(API), &key, work.model)?;
        let server = Server::open(work.server.unwrap_or(SERVER), &signed_in(&home)).await?;
        let cache = home.join(".cache/repolice");
        let programs = Programs::load(&cache.join("compiled"), work.at_once as u32)
            .map_err(|error| format!("Cannot load the programs of the shell: {error:#}."))?;
        let url = format!("https://github.com/{}", work.repository);
        let clone = cache.join("clones").join(format!("{}.git", work.repository));
        let origin = Origin::open(&url, &clone)?;
        let run = Run { model, server, programs: Arc::new(programs), origin, limits: LIMITS };
        run.start(work, &home.join(".local/share/repolice/sessions")).await
    })
}

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Runtime::new().map_err(|error| format!("Cannot start: {error}."))
}

fn home() -> Result<PathBuf, String> {
    Ok(std::env::var_os("HOME").ok_or("There is no HOME.")?.into())
}

/// The file with the sign-in.
fn signed_in(home: &Path) -> PathBuf {
    home.join(".config/repolice/worker.json")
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

/// What all the agents use.
struct Run {
    model: Model,
    server: Server,
    programs: Arc<Programs>,
    origin: Origin,
    limits: Limits,
}

impl Run {
    /// While the server has tasks, keeps `at_once` agents at work. It starts at most `tasks` of them.
    async fn start(self, work: &Work<'_>, sessions: &Path) -> Result<(), String> {
        let Work { repository, kind, tasks, at_once, .. } = *work;
        let first = work.message.map_or_else(
            || {
                FIRST
                    .replace("{repository}", repository)
                    .replace("{kind}", kind)
                    .replace("{model}", work.model)
            },
            ToOwned::to_owned,
        );
        fs::create_dir_all(sessions)
            .map_err(|error| format!("Cannot make {}: {error}.", sessions.display()))?;
        let people = Arc::new(self.origin.people()?);
        let (model, server) = (Arc::new(self.model), Arc::new(self.server));
        let (programs, origin) = (self.programs, Arc::new(self.origin));
        let time = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs());
        let (mut started, mut errors) = (0, 0);
        let mut stop = None;
        let mut agents = JoinSet::new();
        loop {
            let room = (at_once - agents.len()).min(tasks - started);
            if stop.is_none() && room > 0 {
                // An agent that started just now has no task yet, so this can start one too many.
                let waiting = server.waiting(repository, kind, &model.name).await;
                let count = waiting.unwrap_or_else(|why| {
                    stop = Some(why);
                    0
                });
                eprintln!("{count} {kind} tasks wait, and {} agents work.", agents.len());
                for _ in 0..room.min(count) {
                    started += 1;
                    let agent = Talk {
                        id: format!("{time}-{started}"),
                        model: model.clone(),
                        server: server.clone(),
                        shell: Arc::new(Shell::open(programs.clone(), origin.clone())?),
                        people: people.clone(),
                        limits: self.limits,
                    };
                    let (first, sessions) = (first.clone(), sessions.to_owned());
                    agents.spawn(async move { agent.run(&first, &sessions).await });
                }
            }
            let Some(ended) = agents.join_next().await else { break };
            let ended = match ended.map_err(|error| error.to_string()).and_then(|ended| ended) {
                Ok(ended) => ended,
                // The agent cannot write its session.
                Err(why) => {
                    stop = Some(why);
                    continue;
                }
            };
            println!("{}", json!(ended));
            let is_error = matches!(ended.end, End::ApiError | End::Empty);
            errors = if is_error { errors + 1 } else { 0 };
            if let Some(status @ (401 | 402 | 403 | 429)) = ended.status {
                stop = Some(format!("The API of the model gave the status {status}."));
            } else if errors == MOST_ERRORS {
                stop = Some(format!("{errors} agents in a row ended with an error."));
            }
        }
        stop.map_or(Ok(()), Err)
    }
}

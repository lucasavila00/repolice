//! The shell of the model: bash goes in, and the output and the exit code come out. No real shell runs, and nothing can change (ADR 4).
//!
//! `plan.rs` parses the script and refuses what `run.rs` does not do exactly as bash. Each command is the real program, compiled to
//! WebAssembly. `exec.rs` runs it, `wasi.rs` answers its system calls, and `vfs.rs` has the files of the commit.

mod exec;
mod io;
mod plan;
mod run;
#[cfg(test)]
pub mod tests;
mod vfs;
mod wasi;

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

pub use self::exec::Programs;
use self::io::{Input, Io, Sink};
use self::run::Stop;
use self::vfs::Vfs;
use crate::origin::Origin;

/// The stack of the thread of a script. A program of WebAssembly uses a part of it.
const STACK: usize = 32 << 20;
/// The longest time of one script.
const MOST_TIME: Duration = Duration::from_secs(60);
/// The most bytes of an output and of its errors that the model reads.
const MOST_OUT: usize = 50_000;
const MOST_ERR: usize = 10_000;
const TOO_LONG: &str = "it ran for 60 seconds, and was stopped";

/// What happened to a script.
#[derive(Debug)]
enum Ran {
    Ended {
        code: i32,
        out: Vec<u8>,
        err: Vec<u8>,
    },
    /// Nothing ran, and `instead` says what to write in its place.
    Refused {
        what: String,
        instead: String,
    },
    /// A program crashed or used too much. There is no output.
    Broken(String),
}

/// The shell of one conversation. Each script starts in `/repo`, a checkout of the newest commit. The worktrees that a script adds stay
/// for the next ones.
pub struct Shell {
    programs: Arc<Programs>,
    origin: Arc<Origin>,
    files: Arc<Vfs>,
}

impl Shell {
    pub fn open(programs: Arc<Programs>, origin: Arc<Origin>) -> Result<Self, String> {
        let files = Arc::new(Vfs::open(&origin.folder, &origin.newest)?);
        Ok(Self { programs, origin, files })
    }

    /// Runs a script, and gives the text that the model reads.
    pub fn answer(&self, script: &str) -> String {
        match self.run(script) {
            Ran::Ended { code, out, err } => {
                let (mut said, err) = (cut(&out, MOST_OUT), cut(&err, MOST_ERR));
                if !err.trim().is_empty() {
                    let gap = if said.is_empty() || said.ends_with('\n') { "" } else { "\n" };
                    said += &format!("{gap}{err}");
                }
                if said.trim().is_empty() {
                    said = "(no output)".to_owned();
                }
                match code {
                    0 => said,
                    code => format!("{}\n(exit code {code})", said.trim_end()),
                }
            }
            Ran::Refused { what, instead } => {
                format!("The shell refused this, and nothing ran: {what}. In its place: {instead}.")
            }
            Ran::Broken(why) => {
                format!("The shell could not run this command: {why}. Write it in a different way.")
            }
        }
    }

    fn run(&self, script: &str) -> Ran {
        let broken = || Ran::Broken("the shell crashed".to_owned());
        thread::scope(|scope| {
            let started = thread::Builder::new()
                .stack_size(STACK)
                .spawn_scoped(scope, || self.run_here(script));
            started.map_or_else(|_| broken(), |ran| ran.join().unwrap_or_else(|_| broken()))
        })
    }

    fn run_here(&self, script: &str) -> Ran {
        let mut shell = run::Shell {
            programs: &self.programs,
            files: self.files.clone(),
            home: "/".to_owned(),
            cwd: "/repo".to_owned(),
            vars: Default::default(),
            status: 0,
            fetch: &|commit| self.origin.fetch(commit),
            until: Instant::now() + MOST_TIME,
        };
        let io = Io { stdin: Input::Null, out: Sink::buf(), err: Sink::buf() };
        let planned = plan::plan(script, &self.programs).map_err(Stop::Refused);
        match planned.and_then(|list| shell.list(&list, &io)) {
            Ok(()) => Ran::Ended { code: shell.status, out: io.out.take(), err: io.err.take() },
            Err(Stop::Refused(plan::Refusal { what, instead })) => Ran::Refused { what, instead },
            Err(Stop::Broken(why)) => Ran::Broken(why),
        }
    }
}

/// The start and the end of a long text, and how much is not there.
fn cut(bytes: &[u8], most: usize) -> String {
    if bytes.len() <= most {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let (start, end) = (&bytes[..most / 2], &bytes[bytes.len() - most / 2..]);
    format!(
        "{}\n... {} bytes are not here. Ask for less in one command ...\n{}",
        String::from_utf8_lossy(start),
        bytes.len() - 2 * (most / 2),
        String::from_utf8_lossy(end)
    )
}

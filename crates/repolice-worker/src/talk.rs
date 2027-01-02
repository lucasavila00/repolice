//! One agent, which is one conversation: the model calls tools until it calls no more. No code here decides something from a text.

use std::fs::File;
use std::io::Write as _;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use rmcp::model::JsonObject;
use serde::Serialize;
use serde_json::{Value, json};

use crate::model::{Failure, Model};
use crate::server::Server;
use crate::shell::Shell;

const SYSTEM: &str = include_str!("system.md");
/// The most tokens of one answer of the model, with its reasoning.
const MOST_ANSWER: u64 = 32_000;
/// How many empty messages of the model get an answer.
const MOST_EMPTY: usize = 2;
/// The last steps, which have no commands.
const LAST: usize = 5;
const NOW: &str = "You are at the limit of this conversation. No more commands run. Send what you have now with `done`, and say in it what you did not check. When you have nothing to send, call `fail`.";

/// Where a conversation must end.
#[derive(Clone, Copy)]
pub struct Limits {
    pub steps: usize,
    /// Tokens of the whole conversation.
    pub context: u64,
}

pub struct Talk {
    pub id: String,
    pub model: Arc<Model>,
    pub server: Arc<Server>,
    pub shell: Arc<Shell>,
    /// Texts that the model does not get from git, and what it gets.
    pub people: Arc<Vec<(String, &'static str)>>,
    pub limits: Limits,
}

/// How a conversation ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum End {
    /// The model called no more tools.
    NoMoreCalls,
    /// The steps or the tokens of `Limits`.
    Limit,
    /// The model sent only empty messages.
    Empty,
    /// The API of the model gave an error.
    ApiError,
}

/// What a conversation was. What the model said is only in its file.
#[derive(Debug, Serialize)]
pub struct Ended {
    pub id: String,
    pub end: End,
    /// The status of HTTP of an error of the API.
    pub status: Option<u16>,
    pub steps: usize,
    /// The tokens of all the calls.
    pub tokens: u64,
    /// Those of them that the provider had in its cache.
    pub cached_tokens: u64,
    /// Dollars.
    pub cost: f64,
    pub seconds: f64,
}

/// The messages. Each one is a line of a file at once.
struct Messages {
    all: Vec<Value>,
    file: File,
}

impl Messages {
    fn add(&mut self, message: Value) -> Result<(), String> {
        self.note(&message)?;
        self.all.push(message);
        Ok(())
    }

    /// A line that the model does not get.
    fn note(&mut self, line: &Value) -> Result<(), String> {
        writeln!(self.file, "{line}").map_err(|error| format!("Cannot save the session: {error}."))
    }
}

impl Talk {
    /// Starts with `first`, and writes the session in `<folder>/<id>.jsonl`.
    pub async fn run(&self, first: &str, folder: &Path) -> Result<Ended, String> {
        let path = folder.join(format!("{}.jsonl", self.id));
        let file = File::create(&path)
            .map_err(|error| format!("Cannot write {}: {error}.", path.display()))?;
        let mut messages = Messages { all: vec![], file };
        messages.add(json!({ "role": "system", "content": SYSTEM }))?;
        messages.add(json!({ "role": "user", "content": first }))?;
        let (tools, start) = (self.tools(), Instant::now());
        let (mut empty, mut is_last) = (0, false);
        let mut ended = Ended {
            id: self.id.clone(),
            end: End::Limit,
            status: None,
            steps: 0,
            tokens: 0,
            cached_tokens: 0,
            cost: 0.0,
            seconds: 0.0,
        };
        for step in 1..=self.limits.steps {
            // A call has all the messages of the one before, with no change: the provider has them in a cache.
            let body = json!({
                "model": self.model.name, "session_id": self.id, "max_tokens": MOST_ANSWER, "usage": { "include": true },
                "tools": tools, "messages": messages.all,
            });
            let asked = Instant::now();
            let mut said = match self.model.ask(&body).await {
                Ok(said) => said,
                Err(Failure { status, why }) => {
                    eprintln!("{}: {why}", self.id);
                    messages.note(&json!({ "error": why }))?;
                    (ended.end, ended.status) = (End::ApiError, status);
                    break;
                }
            };
            let usage = said["usage"].take();
            let number = |path: &str| usage.pointer(path).and_then(Value::as_u64).unwrap_or(0);
            let used = number("/prompt_tokens") + number("/completion_tokens");
            ended.steps = step;
            ended.tokens += used;
            ended.cached_tokens += number("/prompt_tokens_details/cached_tokens");
            ended.cost += usage["cost"].as_f64().unwrap_or(0.0);
            let seconds = asked.elapsed().as_secs_f64();
            messages.note(&json!({ "step": step, "seconds": seconds, "usage": usage }))?;
            // The message goes back as it came, with its reasoning.
            let message = said["choices"][0]["message"].take();
            let calls = message["tool_calls"].as_array().cloned().unwrap_or_default();
            let is_empty = message["content"].as_str().is_none_or(|text| text.trim().is_empty());
            messages.add(message)?;
            if calls.is_empty() {
                if !is_empty || empty == MOST_EMPTY {
                    ended.end = if is_empty { End::Empty } else { End::NoMoreCalls };
                    break;
                }
                empty += 1;
                messages.add(json!({ "role": "user", "content": "Go on." }))?;
            }
            for call in &calls {
                let content = self.call(&call["function"], is_last).await;
                messages.add(
                    json!({ "role": "tool", "tool_call_id": call["id"], "content": content }),
                )?;
            }
            if !is_last
                && (step + LAST >= self.limits.steps
                    || used + 2 * MOST_ANSWER >= self.limits.context)
            {
                is_last = true;
                messages.add(json!({ "role": "user", "content": NOW }))?;
            }
        }
        ended.seconds = start.elapsed().as_secs_f64();
        messages.note(&json!({ "ended": ended }))?;
        Ok(ended)
    }

    /// Does one call of a tool. An error is a text too: the model corrects it.
    async fn call(&self, function: &Value, is_last: bool) -> String {
        let name = function["name"].as_str().unwrap_or_default();
        let input = function["arguments"].as_str().unwrap_or_default();
        let input: JsonObject = match serde_json::from_str(input) {
            Ok(input) => input,
            Err(error) => {
                return format!(
                    "The arguments are not a correct JSON object: {error}. Send them again."
                );
            }
        };
        if name != "bash" {
            if self.server.tools.iter().any(|tool| tool.name == name) {
                return self.server.call(name, input).await;
            }
            return format!("There is no tool `{name}`.");
        }
        let Some(command) = input.get("command").and_then(Value::as_str) else {
            return "`bash` needs the text `command`.".to_owned();
        };
        if is_last {
            return NOW.to_owned();
        }
        let (shell, script) = (self.shell.clone(), command.to_owned());
        let said = tokio::task::spawn_blocking(move || shell.answer(&script)).await;
        let said = said.unwrap_or_else(|_| "The shell crashed.".to_owned());
        if !command.contains("git") {
            return said;
        }
        self.people.iter().fold(said, |said, (person, other)| said.replace(person, other))
    }

    /// Our shell, and the tools of the server as the server describes them.
    fn tools(&self) -> Vec<Value> {
        let tool = |name: &str, about: &str, input: Value| json!({ "type": "function", "function": { "name": name, "description": about, "parameters": input } });
        let bash = tool(
            "bash",
            "Runs a command, or a script of more than one line. It gives the output and the errors.",
            json!({
                "type": "object",
                "properties": { "command": { "type": "string" } },
                "required": ["command"],
                "additionalProperties": false,
            }),
        );
        let of_server = self.server.tools.iter().map(|one| {
            let about = one.description.as_deref().unwrap_or_default();
            tool(&one.name, about, Value::Object((*one.input_schema).clone()))
        });
        std::iter::once(bash).chain(of_server).collect()
    }
}

//! The MCP server, `/mcp`: how an AI uses the queue. Each call stands alone: there is no session, and `oauth.rs` gives the
//! person of its token.

use std::sync::Arc;

use axum::http::request::Parts;
use repolice_core::Check;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ErrorData, RoleServer, ServerHandler};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sqlx::PgPool;

use crate::activity::{Ending, Started};
use crate::answer::Failure;
use crate::checked;
use crate::checks::{self, Answer, Ended, Kind, Left, Report, Still, Taken, Task};
use crate::config::Config;
use crate::models::model_name;
use crate::push;
use crate::reports;
use crate::sign_in::Person;

pub type Service = StreamableHttpService<Tools, NeverSessionManager>;

const INSTRUCTIONS: &str = "repolice is a linter whose rules are free-form text. This is its queue. \
    To do one task: call take with the repository of the person (<owner>/<name> on GitHub), do what its answer says, and send \
    the result with done. \
    To do more than one task, use subagents, one new subagent for each call of take: with many tasks in one context, each step costs \
    more and the answers get worse. One take can give a few small tasks that belong together: the same subagent does them all. Say to each subagent: call take one time for this repository and this kind on the MCP server \
    repolice, with the exact name of the model that you run on, do what it gives, send the result of each task with done, run the command that done \
    gives, and then answer with the line that done or take gives for it. Only a line that starts with NO tells you that no work is left. \
    The server has a list of the models that can do each kind: when take refuses your model, tell the person, and try no other name. You call no take and read no code yourself. Start the \
    next subagent when one ends, until the person has what they asked for, or a line starts with NO or REFUSED. Run at most three at the same \
    time, or the number that the person says. With no subagents, do one task and stop. \
    To fill the queue: call push, and run the command that it gives. \
    To see the result, which is the checked reports: call reports with no package, which gives the number for each package, and \
    then with one package at a time. \
    Before you write or change a rule (repolice/rules/<name>.md), read \
    https://github.com/lucasavila00/repolice/blob/main/docs/writing-rules.md: a naive rule finds nothing.";

const TOOLS: [&str; 7] = ["push", "take", "done", "fail", "release", "reports", "waiting"];

const INSTALL: &str =
    "cargo install --locked --git https://github.com/lucasavila00/repolice repolice-cli";

/// The MCP server of the install.
pub fn service(config: &Arc<Config>, database: PgPool) -> Service {
    let app = &config.app_url;
    let tools = Tools::new(config.clone(), database);
    // `rmcp` lets an origin with no port match each port.
    let port = app.root.port_or_known_default().unwrap_or_default();
    let host = app.root.host_str().unwrap_or_default();
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_max_request_body_bytes(1 << 20)
        .with_allowed_hosts([app.host.clone()])
        // A page of another site cannot call the tools: the MCP specification asks for this check.
        .with_allowed_origins([format!("{}://{host}:{port}", app.root.scheme())]);
    StreamableHttpService::new(move || Ok(tools.clone()), Arc::default(), config)
}

#[derive(Clone)]
pub struct Tools {
    config: Arc<Config>,
    database: PgPool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PushInput {
    /// The repository on GitHub: `<owner>/<name>`.
    repository: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct TakeInput {
    /// The repository on GitHub: `<owner>/<name>`.
    repository: String,
    /// The exact name of the model that you run on, as its provider writes it in the API, with its version. Examples: `deepseek-v4.1-flash-1214`, `claude-opus-5-6`. It decides which tasks you get. The server knows only the models that a person registered, and refuses each other name: then do no task, tell the person, and do not try another name. Write your own model: a subagent can run on another model than the AI that started it. Write no name of a tool or of an agent, such as `opencode`, and no short name, such as `opus`. What comes before a `/` and after a `:` does not count.
    model: String,
    /// Only tasks of this kind. suspect: find places. hint: find places too. review: check the reports of these places; two different models check each one. decide: the reports on which the two reviews do not agree. With none: the next task of the kinds that your model can do, and a hint when it can do only this.
    kind: Option<Kind>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ReportsInput {
    /// The repository on GitHub: `<owner>/<name>`.
    repository: String,
    /// The package whose reports you want: its folder in the repository. With none: the number of reports of each package.
    package: Option<String>,
    /// The part of the reports of the package. The first one is 1, and the answer says if there is a next one.
    page: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct WaitingInput {
    /// The repository on GitHub: `<owner>/<name>`.
    repository: String,
    /// The exact name of the model, as for `take`.
    model: String,
}

/// The answer of `waiting`, for a program.
#[derive(Serialize, JsonSchema)]
struct Waiting {
    /// Each kind that the model can do.
    kinds: Vec<WaitingKind>,
}

#[derive(Serialize, JsonSchema)]
struct WaitingKind {
    kind: Kind,
    /// How many tasks wait for this model now. One `take` can give more than one of them.
    tasks: usize,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct DoneInput {
    /// The ticket that take gave.
    ticket: String,
    answer: Answer,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct FailInput {
    /// The ticket that take gave.
    ticket: String,
    /// Why you cannot do the task.
    why: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ReleaseInput {
    /// The repository on GitHub: `<owner>/<name>`.
    repository: String,
    /// The number of the task, as the page of the queue shows it.
    number: i64,
}

impl ServerHandler for Tools {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("repolice", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(vec![
            tool::<PushInput>(
                "push",
                "Gives the command that sends the checks of a repository: each rule and package. You run it in a checkout of the repository. A check whose rule or package changed needs a new look. The command needs a number of hours: a package that did not change for this time needs one more look at all its code, after the look at its changes.",
            ),
            tool::<TakeInput>(
                "take",
                "Gives the next task of a repository for your model, with all that is necessary to do it. It can give more than one, when they are small and belong together. Nobody else gets them for two hours.",
            ),
            tool::<DoneInput>(
                "done",
                "Saves the answer of a task, or says what is wrong with its form: then nothing is saved, and you can send it again.",
            ),
            tool::<FailInput>(
                "fail",
                "Gives a task back when you cannot do it, so that another AI can do the work.",
            ),
            tool::<ReleaseInput>(
                "release",
                "Frees a task when its agent was cancelled and its ticket is lost. Call it only when the person asks. If the agent still works, its answer is refused. With the ticket, call fail.",
            ),
            tool::<ReportsInput>(
                "reports",
                "Shows the checked reports of a repository that are open: the code breaks the rule, and a review confirmed it. First call it with no package: it gives the number of reports of each package. Then call it with one package at a time: it gives its reports, in parts when they are many. The `id` of a report is its number on the page of repolice. What you do with them is not a part of repolice. Nothing closes a report directly: correct the code, or write in <package>/repolice-judgements.md why the code is right as it is, and the next check closes it.",
            ),
            tool::<WaitingInput>(
                "waiting",
                "For a program that starts agents: how many tasks take can give to a model now, for each kind that the model can do. It changes nothing. An AI that does tasks does not need it: it calls take.",
            )
            .with_output_schema::<Waiting>(),
        ]))
    }

    async fn call_tool(
        &self,
        call: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let person = context.extensions.get::<Parts>().and_then(|parts| parts.extensions.get());
        let person: &Person =
            person.ok_or_else(|| ErrorData::internal_error("the call has no person", None))?;
        let Some(tool) = TOOLS.into_iter().find(|tool| *tool == call.name) else {
            return Err(ErrorData::invalid_params(format!("no tool {}", call.name), None));
        };
        let answer = self.call(tool, call.arguments.unwrap_or_default(), person).await;
        let Said { ending, text, data, .. } = answer.map_err(|failure| {
            eprintln!("repolice error: the tool {tool}: {failure}");
            ErrorData::internal_error(failure.says().1, None)
        })?;
        if let Some(data) = data {
            return Ok(CallToolResult::structured(data).into());
        }
        let content = vec![ContentBlock::text(text)];
        Ok(match ending {
            Ending::Ok | Ending::Empty => CallToolResult::success(content),
            Ending::Refused | Ending::Invalid | Ending::Error => CallToolResult::error(content),
        }
        .into())
    }
}

fn tool<I: JsonSchema + 'static>(name: &'static str, description: &'static str) -> Tool {
    Tool::new(name, description, Map::new()).with_input_schema::<I>()
}

fn read<T: DeserializeOwned>(input: Map<String, Value>) -> Result<T, Said> {
    serde_json::from_value(input.into())
        .map_err(|error| Said::new(Ending::Invalid, format!("The input is wrong: {error}.")))
}

/// The answer of a tool.
pub struct Said {
    pub ending: Ending,
    pub text: String,
    /// The same as the text, for a program.
    pub data: Option<Value>,
    /// What the log of the calls keeps in place of the text, which has a prompt, a secret or words for the AI.
    line: Option<String>,
    /// The job that the call made or took.
    job: Option<i64>,
}

impl Said {
    fn new(ending: Ending, text: impl Into<String>) -> Self {
        Self { ending, text: text.into(), data: None, line: None, job: None }
    }

    /// The text, or why the tool refuses the call.
    fn of(answer: Result<String, String>) -> Self {
        match answer {
            Ok(text) => Self::new(Ending::Ok, text),
            Err(why) => Self::new(Ending::Refused, why),
        }
    }
}

type Told = Result<Said, Failure>;

impl Tools {
    pub const fn new(config: Arc<Config>, database: PgPool) -> Self {
        Self { config, database }
    }

    /// Calls a tool of `TOOLS`, and writes the call in the log. `reports` and `waiting` only read, so they are not there.
    pub async fn call(
        &self,
        tool: &'static str,
        input: Map<String, Value>,
        person: &Person,
    ) -> Told {
        if tool == "reports" {
            return self.reports(input).await;
        }
        if tool == "waiting" {
            return self.waiting(input).await;
        }
        let call = Started::new(&self.database, tool, Some(&person.email), &input).await;
        let answer = match tool {
            "push" => self.push(input),
            "take" => self.take(input, person).await,
            "done" => self.done(input).await,
            "fail" => self.fail(input).await,
            "release" => self.release(input).await,
            _ => Err(format!("no tool {tool}").into()),
        };
        match &answer {
            Ok(said) => {
                let line = said.line.as_ref().unwrap_or(&said.text);
                call.ended(&self.database, said.ending, line, said.job).await;
            }
            Err(failure) => {
                call.ended(&self.database, Ending::Error, &failure.says().1, None).await;
            }
        }
        answer
    }

    fn push(&self, input: Map<String, Value>) -> Told {
        let PushInput { repository } = match read(input) {
            Ok(input) => input,
            Err(said) => return Ok(said),
        };
        let text = format!(
            "In a checkout of https://github.com/{repository}, at the newest commit of its main branch, run this command in the \
             next five minutes:\n\nrepolice push --full-after-hours HOURS {}\n\n\
             Write a number for HOURS: a package that did not change for this time gets one more look at all its code, after the \
             look at its changes. Each such look costs as much as a first one. The person says the number: with none, ask. A change of only tests needs no new look. Only \
             when the person wants one, add --skip-test-changes=false before the URL.\n\n\
             If the program is not there, or is too old for this command, install it first: {INSTALL}",
            push::url(&self.config, repository.clone())?
        );
        let line = Some("It gave the command, whose URL works for five minutes.".to_owned());
        Ok(Said { line, ..Said::new(Ending::Ok, text) })
    }

    async fn take(&self, input: Map<String, Value>, person: &Person) -> Told {
        let TakeInput { repository, model, kind } = match read(input) {
            Ok(input) => input,
            Err(said) => return Ok(said),
        };
        let model = model_name(&model);
        if model.is_empty() {
            return Ok(Said::new(
                Ending::Invalid,
                "`model` has no name. Write the exact name of the model that you run on.",
            ));
        }
        let kinds = match self.config.models.kinds(kind, &model) {
            Ok(kinds) => kinds,
            Err(why) => return Ok(Said::new(Ending::Refused, why)),
        };
        let tasks =
            checks::take(&self.database, &repository, &kinds, &model, &person.email).await?;
        if let Some(first) = tasks.first() {
            let line =
                |Taken {
                     id, kind, task: Task { check: Check { rule, package, .. }, .. }, ..
                 }: &Taken| {
                    format!("Task {id}: {} {rule} {package}.", kind.name())
                };
            let line = tasks.iter().map(line).collect::<Vec<_>>().join(" ");
            let text = told(&repository, &tasks)?;
            return Ok(Said {
                line: Some(line),
                job: Some(first.id),
                ..Said::new(Ending::Ok, text)
            });
        }
        if checks::is_paused(&self.database, &repository).await? {
            let text = format!(
                "A person paused the queue of {repository}. Take no more tasks, start no subagent, and tell the person."
            );
            return Ok(Said::new(Ending::Empty, text));
        }
        let db = &mut *self.database.acquire().await?;
        let left = checks::left(db, &repository, &model).await?;
        let text = no_task(&kinds, &model, &left);
        Ok(Said { line: last_line(&text), ..Said::new(Ending::Empty, text) })
    }

    async fn done(&self, input: Map<String, Value>) -> Told {
        match read(input) {
            Ok(DoneInput { ticket, answer }) => {
                let ended = checks::done(&self.database, &ticket, &answer).await?;
                Ok(match ended {
                    Ok(Ended { said, line, still: Still { folder, tasks } }) => {
                        let text = if tasks > 0 {
                            format!("{said} {}", go_on(tasks))
                        } else {
                            format!(
                                "{said} Take no other task. Two things are left, in this order:\n\n\
                             1. Run this command, which removes the folder of this task: rm -rf {}\n\
                             2. Then answer with this line, and nothing more:\n\n{line}",
                                path(&folder),
                            )
                        };
                        let line = Some(format!("{said} {line}"));
                        Said { line, ..Said::new(Ending::Ok, text) }
                    }
                    Err(why) => Said::new(Ending::Refused, why),
                })
            }
            Err(said) => Ok(said),
        }
    }

    async fn fail(&self, input: Map<String, Value>) -> Told {
        match read(input) {
            Ok(FailInput { ticket, why }) => {
                let ended = checks::fail(&self.database, &ticket, &why).await?;
                Ok(Said::of(ended.map(|Still { folder, tasks }| {
                    let next = if tasks > 0 {
                        go_on(tasks)
                    } else {
                        format!("Now run this command, which removes the folder of this task: rm -rf {}", path(&folder))
                    };
                    format!("The task is free for another AI. {next}")
                })))
            }
            Err(said) => Ok(said),
        }
    }

    async fn release(&self, input: Map<String, Value>) -> Told {
        let ReleaseInput { repository, number } = match read(input) {
            Ok(input) => input,
            Err(said) => return Ok(said),
        };
        Ok(Said::of(if checks::release(&self.database, &repository, number).await? {
            Ok(format!("Task {number} is free for another AI. Its old ticket does not work now."))
        } else {
            Err(format!(
                "No AI has task {number} of {repository} now: it waits, it has an end, or it is not there."
            ))
        }))
    }

    async fn waiting(&self, input: Map<String, Value>) -> Told {
        let WaitingInput { repository, model } = match read(input) {
            Ok(input) => input,
            Err(said) => return Ok(said),
        };
        let model = model_name(&model);
        let can = self.config.models.all(&model);
        if can.is_empty() {
            let why = format!("The model {model} is not registered on this server.");
            return Ok(Said::new(Ending::Refused, why));
        }
        if !checks::is_known(&self.database, &repository, None).await? {
            let why = format!("repolice has no checks of the repository {repository}.");
            return Ok(Said::new(Ending::Refused, why));
        }
        let mut kinds = vec![];
        for kind in can {
            let tasks = checks::can_take(&self.database, &repository, kind, &model).await?;
            kinds.push(WaitingKind { kind, tasks });
        }
        let data = serde_json::to_value(Waiting { kinds })?;
        Ok(Said { data: Some(data.clone()), ..Said::new(Ending::Ok, data.to_string()) })
    }

    async fn reports(&self, input: Map<String, Value>) -> Told {
        let ReportsInput { repository, package, page } = match read(input) {
            Ok(input) => input,
            Err(said) => return Ok(said),
        };
        let refused = |why: String| Ok(Said::new(Ending::Refused, why));
        if !checks::is_known(&self.database, &repository, None).await? {
            return refused(format!("repolice has no checks of the repository {repository}."));
        }
        let Some(package) = package else {
            if page.is_some() {
                return refused(
                    "With no `package`, there are no parts: leave out `page`.".to_owned(),
                );
            }
            let sums = reports::sums(&self.database, Some(&repository), None, false).await?;
            return Ok(Said::new(Ending::Ok, checked::overview(&repository, &sums)));
        };
        let (open, waiting) = checks::checked(&self.database, &repository, Some(&package)).await?;
        if open.is_empty() && !checks::is_known(&self.database, &repository, Some(&package)).await?
        {
            return refused(format!(
                "{repository} has no package {package}. To see the packages that have open reports, call reports with no `package`."
            ));
        }
        Ok(Said::of(checked::part(&package, &open, waiting, page.unwrap_or(1))?))
    }
}

/// The line that an AI gives to the one that started it.
fn last_line(text: &str) -> Option<String> {
    text.lines().last().map(ToOwned::to_owned)
}

/// The answer of `take` when it has no task for this model. That this model can do no more is not the same as an empty queue.
pub fn no_task(kinds: &[Kind], model: &str, Left { wait, second_reviews, .. }: &Left) -> String {
    let mut why = Vec::new();
    if *wait > 0 && kinds.contains(&Kind::Suspect) {
        // Each check that waits is for this model, except those that it failed too often.
        why.push(format!(
            "{model} failed the {wait} checks that wait, so another model must do them."
        ));
    }
    if *wait > 0 && kinds.contains(&Kind::Hint) {
        why.push(format!(
            "{model} has no more hints to give, but this is not the end of the work: {wait} checks wait for a suspect task."
        ));
    }
    if *second_reviews > 0 && kinds.contains(&Kind::Review) {
        why.push(format!(
            "{second_reviews} reviews wait for another model, because {model} did the first review of them."
        ));
    }
    if why.is_empty() {
        why.push(format!("There is no work for {model} now."));
    }
    let why = why.join(" ");
    let kind = if let [kind] = kinds { kind.name() } else { "open" };
    format!(
        "No {kind} task is there for you. You did no task. Your last message is this line, and nothing more:\n\n\
         NO {kind} TASK. {why}"
    )
}

/// What an AI does when it still has tasks that it took together.
fn go_on(tasks: usize) -> String {
    format!(
        "You took more than one task, and {tasks} of them have no answer yet. Keep the folder, and go on with the next one: the last \
         `done` says what comes after it."
    )
}

/// The folder with the files of a task, on the computer of the AI.
fn path(folder: &str) -> String {
    format!("/tmp/repolice/{folder}")
}

/// The tasks that an AI took, as it reads them: what each one has of its own, and then the prompt of their kind.
pub fn told(repository: &str, tasks: &[Taken]) -> Result<String, Failure> {
    let [first, others @ ..] = tasks else { return Err("there is no task to tell".into()) };
    let Taken { kind, ticket, task: Task { commit, .. }, .. } = first;
    let files = format!(
        include_str!("../prompts/files.md"),
        commit = commit,
        folder = path(&checks::folder(ticket))
    );
    let head = format!("Repository: https://github.com/{repository}\nCommit: {commit}\n");
    let mut text = if others.is_empty() {
        format!("{}{head}\n{files}{}", name(first), own(first)?)
    } else {
        let mut text = format!("{head}\n{}\n{files}", include_str!("../prompts/batch.md"));
        for (at, task) in tasks.iter().enumerate() {
            text +=
                &format!("# Task {} of {}\n\n{}{}\n", at + 1, tasks.len(), name(task), own(task)?);
        }
        text
    };
    if tasks.iter().any(|task| task.task.base.is_some()) {
        text += include_str!("../prompts/difference.md");
    }
    let prompt = match kind {
        Kind::Suspect | Kind::Hint => include_str!("../prompts/suspect.md"),
        Kind::Review => include_str!("../prompts/review.md"),
        Kind::Decide => {
            text += concat!("\n", include_str!("../prompts/decide.md"));
            include_str!("../prompts/review.md")
        }
    };
    Ok(format!("{text}\n{prompt}"))
}

/// The ticket of a task, and its rule and package.
fn name(
    Taken { ticket, task: Task { check: Check { rule, package, .. }, .. }, .. }: &Taken,
) -> String {
    format!("Ticket: {ticket}\nRule: repolice/rules/{rule}.md\nPackage: {package}\n")
}

/// What the AI needs for this task, and for no other one.
fn own(Taken { kind, task, reports, .. }: &Taken) -> Result<String, Failure> {
    let Task { commit, check: Check { package, .. }, before, base, .. } = task;
    if kind.is_look() {
        let Some(base) = base else { return Ok(String::new()) };
        let place = |report: &Report| json!({ "number": report.id, "file": report.file, "code": report.code, "rule": report.sentence });
        let known = serde_json::to_string_pretty(&reports.iter().map(place).collect::<Vec<_>>())?;
        return Ok(format!(
            "Before: {base}\nDifference: git diff {base} {commit} -- {package}\nOpen reports:\n{known}\n\n"
        ));
    }
    let reports = serde_json::to_string_pretty(reports)?;
    let mut text = format!("Judgements: {package}/repolice-judgements.md\nReports:\n{reports}\n");
    if *kind == Kind::Decide {
        text += &format!("The two reviews:\n{}\n", serde_json::to_string_pretty(before)?);
    }
    Ok(text)
}

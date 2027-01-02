//! Whole runs with a real git, a fake model and a fake MCP server. They cost nothing.

use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{any_service, post};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::{Map, Value, json};
use tempfile::TempDir;
use tokio::net::TcpListener;

use super::*;

const KEY: &str = "the-key-of-the-test";

/// A repository with two commits.
pub struct Repository {
    folder: PathBuf,
    pub first: String,
    pub last: String,
}

impl Repository {
    fn git(&self, args: &[&str]) -> String {
        let person = ["-c", "user.name=Real Name", "-c", "user.email=real@example.org"];
        let ran = Command::new("git").args(person).args(args).current_dir(&self.folder).output();
        let ran = ran.unwrap();
        assert!(ran.status.success(), "{args:?}: {}", String::from_utf8_lossy(&ran.stderr));
        String::from_utf8(ran.stdout).unwrap().trim().to_owned()
    }

    pub fn commit(&self, file: &str, text: &str, message: &str) -> String {
        fs::write(self.folder.join(file), text).unwrap();
        self.git(&["add", "."]);
        self.git(&["commit", "-qm", message]);
        self.git(&["rev-parse", "HEAD"])
    }
}

pub fn repository(temp: &TempDir) -> (Repository, Origin) {
    let folder = temp.path().join("repository");
    fs::create_dir_all(folder.join("src")).unwrap();
    let mut repository = Repository { folder, first: String::new(), last: String::new() };
    repository.git(&["init", "-q", "-b", "main"]);
    fs::write(repository.folder.join("src/b.rs"), "fn b() {}\n").unwrap();
    repository.first = repository.commit("a.txt", "old\n", "one");
    repository.last = repository.commit("a.txt", "new\n", "two");
    let url = format!("file://{}", repository.folder.display());
    let origin = Origin::open(&url, &temp.path().join("clone")).unwrap();
    assert_eq!(origin.newest, repository.last);
    (repository, origin)
}

/// Gives its answers in order, and keeps what it got.
#[derive(Clone, Default)]
struct Fake {
    answers: Arc<Mutex<VecDeque<(u16, Value)>>>,
    got: Arc<Mutex<Vec<Value>>>,
}

/// The fake API of the model.
async fn answer(
    State(fake): State<Fake>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
    assert_eq!(headers["authorization"], format!("Bearer {KEY}"));
    fake.got.lock().unwrap().push(body);
    let (status, answer) = fake.answers.lock().unwrap().pop_front().expect("one more answer");
    (StatusCode::from_u16(status).unwrap(), Json(answer))
}

/// The fake MCP server.
impl ServerHandler for Fake {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let tool = |name| Tool::new(name, "From the server.", Map::new());
        Ok(ListToolsResult::with_all_items(["push", "take", "done", "fail"].map(tool).into()))
    }

    async fn call_tool(
        &self,
        call: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        self.got.lock().unwrap().push(json!([call.name, call.arguments]));
        let (_, said) = self.answers.lock().unwrap().pop_front().expect("one more answer");
        let content = vec![ContentBlock::text(said.as_str().unwrap())];
        // For the model there is no difference between the two: it reads the text.
        Ok(CallToolResult::error(content).into())
    }
}

fn calls(calls: &[(&str, Value)]) -> (u16, Value) {
    let calls: Vec<Value> = calls
        .iter()
        .enumerate()
        .map(|(at, (name, input))| json!({ "id": format!("call-{at}"), "type": "function", "function": { "name": name, "arguments": input.to_string() } }))
        .collect();
    said(json!({ "role": "assistant", "content": null, "reasoning": "hm", "tool_calls": calls }))
}

fn text(text: &str) -> (u16, Value) {
    said(json!({ "role": "assistant", "content": text }))
}

fn said(message: Value) -> (u16, Value) {
    let usage = json!({ "total_tokens": 110, "cost": 0.001 });
    (200, json!({ "choices": [{ "message": message }], "usage": usage }))
}

struct Ran {
    result: Result<(), String>,
    /// What the model got in each call.
    model: Vec<Value>,
    /// The calls of the MCP server.
    server: Vec<Value>,
    sessions: Vec<String>,
}

impl Ran {
    /// The last text that the model got in its call `at`.
    fn last(&self, at: usize) -> &str {
        self.model[at]["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap()
    }
}

/// Runs the program with these answers of the model and of the server.
async fn run(
    temp: &TempDir,
    times: usize,
    steps: usize,
    model: Vec<(u16, Value)>,
    server: &[&str],
) -> Ran {
    let (_, origin) = repository(temp);
    let fake =
        |answers: Vec<_>| Fake { answers: Arc::new(Mutex::new(answers.into())), ..Fake::default() };
    let (model, server) =
        (fake(model), fake(server.iter().map(|text| (200, json!(text))).collect()));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let tools = server.clone();
    let mcp = StreamableHttpService::new(
        move || Ok(tools.clone()),
        Arc::<NeverSessionManager>::default(),
        StreamableHttpServerConfig::default().with_legacy_session_mode(false),
    );
    let app = axum::Router::new()
        .route("/chat", post(answer))
        .with_state(model.clone())
        .route("/mcp", any_service(mcp));
    tokio::spawn(async move { axum::serve(listener, app).await });
    let run = Run {
        model: Model::new(&format!("{url}/chat"), &format!("{KEY}\n"), "provider/model").unwrap(),
        server: Server::open(&format!("{url}/mcp"), &temp.path().join("no-sign-in")).await.unwrap(),
        programs: shell::tests::programs(temp),
        origin,
        limits: Limits { steps, context: 1_000_000 },
    };
    let sessions = temp.path().join("sessions");
    let result = run.start("Do it.", times, 1, &sessions).await;
    let mut files: Vec<_> =
        fs::read_dir(sessions).unwrap().map(|file| file.unwrap().path()).collect();
    files.sort();
    let sessions = files.into_iter().map(|file| fs::read_to_string(file).unwrap()).collect();
    let got = |fake: Fake| std::mem::take(&mut *fake.got.lock().unwrap());
    Ran { result, model: got(model), server: got(server), sessions }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_model_calls_the_server_itself() {
    let temp = tempfile::tempdir().unwrap();
    let model = vec![
        calls(&[("take", json!({ "kind": "x" }))]),
        calls(&[
            ("bash", json!({ "command": "cat < a.txt" })),
            ("bash", json!({ "command": "echo git Real Name real@example.org" })),
        ]),
        calls(&[("done", json!({ "n": 1 }))]),
        calls(&[("done", json!({ "n": 2 }))]),
        calls(&[("push", json!({}))]),
        text("Well.\nSaved. 3 are left."),
        calls(&[("take", json!({}))]),
        text("NO x TASK."),
    ];
    let ran =
        run(&temp, 5, 50, model, &["The work.", "Not correct.", "Saved.", "NO x TASK."]).await;
    assert_eq!(ran.result, Ok(()));
    // Five were asked for, and the second one said that there is no more.
    assert_eq!(ran.sessions.len(), 2);
    assert_eq!(
        ran.server,
        [
            json!(["take", { "kind": "x" }]),
            json!(["done", { "n": 1 }]),
            json!(["done", { "n": 2 }]),
            json!(["take", {}]),
        ]
    );
    let tools = ran.model[0]["tools"].as_array().unwrap();
    let names: Vec<_> =
        tools.iter().map(|tool| tool["function"]["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["bash", "take", "done", "fail"]);
    assert_eq!(tools[1]["function"]["description"], "From the server.");
    assert_eq!(ran.model[0]["messages"][1]["content"], "Do it.");
    assert_eq!(ran.last(1), "The work.");
    assert_eq!(ran.model[2]["messages"][5]["content"], "new\n");
    assert_eq!(ran.last(2), "git A Person person@example.com\n");
    assert_eq!(ran.last(3), "Not correct.");
    assert_eq!(ran.last(5), "There is no tool `push`.");
    // Each call starts with all of the one before, as the model wrote it: this is what the cache of a provider needs.
    for at in 1..6 {
        let [before, after] = [at - 1, at].map(|at| ran.model[at]["messages"].as_array().unwrap());
        assert!(after.starts_with(before));
    }
    assert_eq!(ran.model[1]["messages"][2]["reasoning"], "hm");
    assert_eq!(ran.model[6]["messages"].as_array().unwrap().len(), 2);
    assert!(ran.sessions[0].contains("The work.") && !ran.sessions[0].contains(KEY));
}

#[tokio::test(flavor = "multi_thread")]
async fn at_the_limit_no_command_runs() {
    let temp = tempfile::tempdir().unwrap();
    let command = || calls(&[("bash", json!({ "command": "echo a" }))]);
    let model = vec![text(""), command(), command(), calls(&[("fail", json!({}))]), text("Free.")];
    let ran = run(&temp, 1, 7, model, &["Free."]).await;
    assert_eq!(ran.result, Ok(()));
    assert_eq!(ran.last(1), "Your message is empty. Continue.");
    assert!(ran.last(2).contains("No more commands run"));
    assert!(ran.last(3).contains("No more commands run"));
    assert_eq!(ran.server, [json!(["fail", {}])]);

    let model = (0..6).map(|_| command()).collect();
    let ran = run(&tempfile::tempdir().unwrap(), 3, 6, model, &[]).await;
    assert!(ran.result.unwrap_err().contains("did not end in 6 steps"));
    assert_eq!(ran.sessions.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_credit_all_stops() {
    let temp = tempfile::tempdir().unwrap();
    let model = vec![(402, json!({ "error": { "code": 402, "message": "no credit" } }))];
    let ran = run(&temp, 3, 50, model, &[]).await;
    assert!(ran.result.unwrap_err().contains("402"));
    assert_eq!(ran.sessions.len(), 1);
}

#[test]
fn the_command_line() {
    let args = ["run", "--times", "2", "a/b", "--kind", "x"].map(str::to_owned);
    let (words, values) = options(&args).unwrap();
    assert_eq!((words, values["--times"], values["--kind"]), (vec!["run", "a/b"], "2", "x"));
    assert!(options(&["--times".to_owned()]).is_err() && options(&["--other".to_owned()]).is_err());
    assert!(is_repository("lucasavila00/aula.web"));
    for wrong in ["a", "a/b/c", "../b", "a/..", "a/", "a/b c"] {
        assert!(!is_repository(wrong), "{wrong}");
    }
}

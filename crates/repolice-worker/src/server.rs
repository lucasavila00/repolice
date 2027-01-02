//! The MCP server and the sign-in, with the client of `rmcp`.

use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use rmcp::model::{CallToolRequestParams, CallToolResult, JsonObject, Tool};
use rmcp::service::RunningService;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::auth::{
    AuthClient, AuthError, AuthorizationManager, AuthorizationRequest, CredentialRefreshGuard,
    CredentialStore, OAuthState, StoredCredentials,
};
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::{RoleClient, ServiceExt as _};
use serde::Deserialize;
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::TcpListener;

/// The tools of the server that the model gets. The others are for a person.
const TOOLS: [&str; 3] = ["take", "done", "fail"];

pub struct Server {
    client: RunningService<RoleClient, ()>,
    pub tools: Vec<Tool>,
}

impl Server {
    /// Connects to the server at `url`, with the sign-in in the file `signed_in` when there is one.
    pub async fn open(url: &str, signed_in: &Path) -> Result<Self, String> {
        let failed = |error: &dyn std::fmt::Display| {
            format!("Cannot use {url}: {error}. To sign in, run: repolice login")
        };
        let config = StreamableHttpClientTransportConfig::with_uri(url);
        let client = if signed_in.exists() {
            let mut manager = manager(url, signed_in).await.map_err(|error| failed(&error))?;
            if !manager.initialize_from_store().await.map_err(|error| failed(&error))? {
                return Err(failed(&"the sign-in is of another server"));
            }
            let client = AuthClient::new(reqwest::Client::default(), manager);
            let transport = StreamableHttpClientTransport::with_client(client, config);
            ().serve(transport).await
        } else {
            let client = reqwest::Client::default();
            ().serve(StreamableHttpClientTransport::with_client(client, config)).await
        };
        let client = client.map_err(|error| failed(&error))?;
        let mut tools = client.list_all_tools().await.map_err(|error| failed(&error))?;
        tools.retain(|tool| TOOLS.contains(&&*tool.name));
        Ok(Self { client, tools })
    }

    /// How many tasks of this kind the server has now for the model.
    pub async fn waiting(
        &self,
        repository: &str,
        kind: &str,
        model: &str,
    ) -> Result<usize, String> {
        let input = [("repository", repository), ("model", model)];
        let input = input.map(|(name, value)| (name.to_owned(), value.into()));
        let call =
            CallToolRequestParams::new("waiting").with_arguments(input.into_iter().collect());
        let answer = self.client.call_tool(call).await;
        let answer = answer.map_err(|error| format!("The server gave no answer: {error}"))?;
        if answer.is_error == Some(true) {
            return Err(text(&answer));
        }
        let Waiting { kinds } = answer
            .into_typed()
            .map_err(|error| format!("The server gave a wrong answer to waiting: {error}."))?;
        let one = kinds.into_iter().find(|one| one.kind == kind);
        let why = || format!("The model {model} cannot do the kind {kind} on this server.");
        one.map(|one| one.tasks).ok_or_else(why)
    }

    /// Calls a tool, and gives the text of its answer.
    pub async fn call(&self, tool: &str, input: JsonObject) -> String {
        let call = CallToolRequestParams::new(tool.to_owned()).with_arguments(input);
        match self.client.call_tool(call).await {
            Ok(answer) => text(&answer),
            Err(error) => format!("The server gave no answer: {error}"),
        }
    }
}

fn text(answer: &CallToolResult) -> String {
    let texts = answer.content.iter().filter_map(|part| part.as_text());
    texts.map(|part| &*part.text).collect::<Vec<_>>().join("\n")
}

/// The answer of the tool `waiting`.
#[derive(Deserialize)]
struct Waiting {
    kinds: Vec<WaitingKind>,
}

#[derive(Deserialize)]
struct WaitingKind {
    kind: String,
    tasks: usize,
}

async fn manager(url: &str, signed_in: &Path) -> Result<AuthorizationManager, AuthError> {
    let mut manager = AuthorizationManager::new(url).await?;
    manager.set_credential_store(Store(signed_in.to_owned()));
    Ok(manager)
}

/// Signs in: the person opens the address in a browser, and the browser comes back to this computer.
pub async fn sign_in(url: &str, signed_in: &Path) -> Result<(), String> {
    let failed = |error: &dyn std::fmt::Display| format!("Cannot sign in to {url}: {error}.");
    let listener = TcpListener::bind("127.0.0.1:0").await.map_err(|error| failed(&error))?;
    let here = listener.local_addr().map_err(|error| failed(&error))?;
    let back = format!("http://{here}/callback");
    let manager = manager(url, signed_in).await.map_err(|error| failed(&error))?;
    let mut state = OAuthState::Unauthorized(manager);
    let request = AuthorizationRequest::new(&back).with_client_name("repolice");
    state.start_authorization(request).await.map_err(|error| failed(&error))?;
    let address = state.get_authorization_url().await.map_err(|error| failed(&error))?;
    println!("Open this address in your browser:\n\n{address}\n");
    let answer = loop {
        let (stream, _) = listener.accept().await.map_err(|error| failed(&error))?;
        let mut stream = BufReader::new(stream);
        let mut line = String::new();
        if stream.read_line(&mut line).await.is_err() {
            continue;
        }
        let path = line.split(' ').nth(1).unwrap_or_default();
        // A browser also asks for an icon.
        let is_answer = path.starts_with("/callback?");
        let (status, text) = if is_answer {
            ("200 OK", "Go back to the terminal. You can close this page.")
        } else {
            ("404 Not Found", "There is nothing here.")
        };
        let page = format!(
            "HTTP/1.1 {status}\r\ncontent-type: text/plain\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
            text.len()
        );
        // The sign-in works also when the browser does not get the page.
        let _ = stream.write_all(page.as_bytes()).await;
        if is_answer {
            break format!("http://{here}{path}");
        }
    };
    state.handle_callback_url(&answer).await.map_err(|error| failed(&error))
}

/// The sign-in in a file that only this person can read.
struct Store(PathBuf);

impl Store {
    fn write(&self, credentials: &StoredCredentials) -> std::io::Result<()> {
        fs::create_dir_all(self.0.parent().unwrap_or(Path::new(".")))?;
        // A crash must not leave a half of the file.
        let new = self.0.with_extension("new");
        let _ = fs::remove_file(&new);
        let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new)?;
        file.write_all(&serde_json::to_vec_pretty(credentials)?)?;
        file.sync_all()?;
        fs::rename(new, &self.0)
    }
}

fn store_error(error: impl std::fmt::Display) -> AuthError {
    AuthError::CredentialStoreError(error.to_string())
}

#[async_trait]
impl CredentialStore for Store {
    async fn load(&self) -> Result<Option<StoredCredentials>, AuthError> {
        if !self.0.exists() {
            return Ok(None);
        }
        let text = fs::read(&self.0).map_err(store_error)?;
        serde_json::from_slice(&text).map(Some).map_err(store_error)
    }

    async fn save(&self, credentials: StoredCredentials) -> Result<(), AuthError> {
        self.write(&credentials).map_err(store_error)
    }

    async fn clear(&self) -> Result<(), AuthError> {
        if self.0.exists() { fs::remove_file(&self.0).map_err(store_error) } else { Ok(()) }
    }

    /// The server gives a new refresh token each time, and an old one ends the sign-in. So two programs must not use one together.
    async fn acquire_refresh_guard(&self) -> Result<Option<CredentialRefreshGuard>, AuthError> {
        let path = self.0.with_extension("lock");
        let lock = tokio::task::spawn_blocking(move || {
            let file = File::create(path)?;
            file.lock()?;
            Ok::<_, std::io::Error>(file)
        });
        let file = lock.await.map_err(store_error)?.map_err(store_error)?;
        Ok(Some(CredentialRefreshGuard::new(file)))
    }
}

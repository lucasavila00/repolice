//! `/push/<key>`: where `repolice push` sends the checks of a commit. The program has no sign-in: the MCP tool `push` gives the
//! URL to an AI that has one. The key is the repository and the end of the URL, sealed, so the server keeps nothing.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use repolice_core::Checks;
use serde::{Deserialize, Serialize};

use crate::answer::{Failure, text};
use crate::checks;
use crate::config::Config;
use crate::sealed::{self, Use};
use crate::server::Server;
use crate::session::now;

/// A URL works for five minutes.
const SECONDS: i64 = 5 * 60;

#[derive(Deserialize, Serialize)]
pub struct Key {
    pub repository: String,
    pub expires_at: i64,
}

/// A URL that adds checks to the queue of `repository`.
pub fn url(config: &Config, repository: String) -> Result<String, Failure> {
    let key = Key { repository, expires_at: now()? + SECONDS };
    let key = sealed::seal_value(&config.token_signing_secret, Use::Push, "", &key)?;
    Ok(format!("{}/push/{key}", config.app_url.url))
}

pub async fn push(
    State(server): State<Arc<Server>>,
    Path(key): Path<String>,
    Json(sent): Json<Checks>,
) -> Result<Response, Failure> {
    let key: Option<Key> =
        sealed::open_value(&server.config.token_signing_secret, Use::Push, "", &key);
    let now = now()?;
    let Some(Key { repository, .. }) = key.filter(|key| key.expires_at > now) else {
        let old = "This URL does not work. It works for five minutes: get a new one from the MCP tool push.";
        return Ok(text(StatusCode::FORBIDDEN, old));
    };
    let added = checks::push(&server.database, &repository, &sent).await?;
    let all = sent.checks.len();
    Ok(text(StatusCode::OK, format!("{repository}: {added} new tasks of {all} checks.")))
}

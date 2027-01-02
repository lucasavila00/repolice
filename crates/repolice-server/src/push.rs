//! `/push/<key>`: where `repolice push` sends the checks of a commit. The program has no sign-in: the MCP tool `push` gives the
//! URL to an AI that has one. The key is the repository and the end of the URL, sealed, so the server keeps nothing.

use std::sync::Arc;

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use repolice_core::Push;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::activity::{Ending, Started};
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

/// A URL that takes the checks of `repository`.
pub fn url(config: &Config, repository: String) -> Result<String, Failure> {
    let key = Key { repository, expires_at: now()? + SECONDS };
    let key = sealed::seal_value(&config.token_signing_secret, Use::Push, "", &key)?;
    Ok(format!("{}/push/{key}", config.app_url.url))
}

pub async fn push(
    State(server): State<Arc<Server>>,
    Path(key): Path<String>,
    sent: Result<Json<Push>, JsonRejection>,
) -> Result<Response, Failure> {
    let key: Option<Key> =
        sealed::open_value(&server.config.token_signing_secret, Use::Push, "", &key);
    let old =
        "This URL does not work. It works for five minutes: get a new one from the MCP tool push.";
    // Anyone can send a key that this server did not make. Such a request is not in the log of the calls: it could fill the disk.
    let Some(Key { repository, expires_at }) = key else {
        return Ok(text(StatusCode::FORBIDDEN, old));
    };
    let mut input = Map::from_iter([("repository".to_owned(), Value::from(&*repository))]);
    if let Ok(Json(sent)) = &sent {
        input.insert("commit".to_owned(), (&*sent.checks.commit).into());
        input.insert("checks".to_owned(), sent.checks.checks.len().into());
        input.insert("full_after_hours".to_owned(), sent.full_after_hours.into());
        input.insert("skip_test_changes".to_owned(), sent.skip_test_changes.into());
    }
    let call = Started::new(&server.database, "upload", None, &input).await;
    let (ending, status, said) = if expires_at <= now()? {
        (Ending::Refused, StatusCode::FORBIDDEN, old.to_owned())
    } else {
        match sent {
            Err(wrong) => (Ending::Invalid, wrong.status(), wrong.body_text()),
            Ok(Json(sent)) => match checks::push(&server.database, &repository, &sent).await {
                Ok(need) => {
                    let all = sent.checks.checks.len();
                    let said = format!("{repository}: {need} of {all} checks need a new look.");
                    (Ending::Ok, StatusCode::OK, said)
                }
                Err(failure) => {
                    let (status, said) = failure.told();
                    (Ending::Error, status, said)
                }
            },
        }
    };
    call.ended(&server.database, ending, &said, None).await;
    Ok(text(status, said))
}

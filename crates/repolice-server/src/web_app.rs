//! The built web app of `packages/repolice-web`: its HTML documents and its files, in memory.

use std::collections::HashMap;
use std::fs;
use std::path::Path as FilePath;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{Html, IntoResponse as _, Response};
use html_escape::encode_text;

use crate::answer::Failure;
use crate::server::Server;
use crate::session::id_of;

#[derive(Default)]
pub struct WebApp {
    /// Another build has another one: a tab of an old build loads in full.
    pub version: String,
    /// The HTML of a page, with `<!--page-->` at the place of its data.
    pub document: String,
    /// The HTML of a page that says one thing, with `<!--message-->` at its place.
    pub message: String,
    files: HashMap<String, Bytes>,
}

impl WebApp {
    /// The web app that `pnpm build` wrote in `folder`.
    pub fn read(folder: &FilePath) -> Result<Self, Failure> {
        let text = |name: &str| {
            let path = folder.join(name);
            fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))
        };
        let (document, message) = (text("page.html")?, text("message.html")?);
        let mut files = HashMap::new();
        for entry in fs::read_dir(folder.join("app"))? {
            let entry = entry?;
            let name = entry.file_name().into_string().map_err(|_| "a file has a wrong name")?;
            files.insert(name, fs::read(entry.path())?.into());
        }
        // The document has the names of the files, and each name has the hash of its content.
        Ok(Self { version: id_of(&document)[..16].to_owned(), document, message, files })
    }

    /// A page that says `text`, for an answer that is not a page of the web app.
    pub fn say(&self, status: StatusCode, text: &str) -> Response {
        (status, Html(self.message.replace("<!--message-->", &encode_text(text)))).into_response()
    }
}

/// `/app/<name>`: a file of the web app. Its name has a hash, so its content never changes.
pub async fn file(State(server): State<Arc<Server>>, Path(name): Path<String>) -> Response {
    let Some(file) = server.web_app.files.get(&name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let kind = match name.rsplit_once('.').map(|(_, end)| end) {
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        _ => "application/octet-stream",
    };
    let keeps = "public, max-age=31536000, immutable";
    ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, keeps)], file.clone()).into_response()
}

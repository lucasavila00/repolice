//! The config of the server: variables of the environment.

use std::env;
use std::path::PathBuf;

use url::Url;

use crate::answer::Failure;
use crate::models::Models;

pub struct Config {
    /// The folder of the built web app.
    pub web_app: PathBuf,
    /// The pages and MCP.
    pub app_url: Origin,
    /// The OIDC issuer of the sign-in. Each person who can sign in there can use the queue.
    pub oidc_issuer_url: String,
    /// The client of the app at the issuer.
    pub oidc_client_id: String,
    /// The secret of this client.
    pub client_secret: String,
    /// The keys of all that the server seals come from it.
    pub token_signing_secret: String,
    /// Which model can do which kind of task.
    pub models: Models,
}

/// The origin of a URL.
pub struct Origin {
    /// For example `https://repolice.example.com`.
    pub url: String,
    /// The URL of its path `/`.
    pub root: Url,
    /// The `Host` header of its requests, for example `repolice.example.com` or `localhost:8787`.
    pub host: String,
}

impl Origin {
    pub fn read(url: &str) -> Result<Self, Failure> {
        let root = Url::parse(url)?;
        let url = root.origin().ascii_serialization();
        let host = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"));
        let host = host.ok_or_else(|| format!("{root} is not an http or https URL"))?.to_owned();
        Ok(Self { url, root, host })
    }

    /// Whether browsers reach it with TLS.
    pub fn secure(&self) -> bool {
        self.url.starts_with("https:")
    }
}

impl Config {
    pub fn read() -> Result<Self, Failure> {
        let token_signing_secret = variable("TOKEN_SIGNING_SECRET")?;
        if token_signing_secret.len() < 32 {
            return Err("TOKEN_SIGNING_SECRET must have 32 characters or more: make one with `openssl rand -hex 32`".into());
        }
        Ok(Self {
            web_app: variable("WEB_APP")?.into(),
            app_url: Origin::read(&variable("APP_URL")?)?,
            oidc_issuer_url: variable("OIDC_ISSUER_URL")?,
            oidc_client_id: variable("OIDC_CLIENT_ID")?,
            client_secret: variable("OIDC_CLIENT_SECRET")?,
            token_signing_secret,
            models: Models::read()?,
        })
    }
}

pub fn variable(name: &str) -> Result<String, Failure> {
    let value = env::var(name).ok().filter(|value| !value.is_empty());
    Ok(value.ok_or_else(|| format!("the environment variable {name} is not set"))?)
}

//! The state of the server, and its routes.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{any, get, post};
use reqwest::Client;
use reqwest::redirect::Policy;
use sqlx::PgPool;

use crate::answer::{Failure, text};
use crate::config::Config;
use crate::issuer::Discovery;
use crate::paths::{AUTHORIZE, CALLBACK, MCP, OAUTH_RESOURCE, OAUTH_SERVER, REGISTER, TOKEN};
use crate::web_app::{self, WebApp};
use crate::{mcp, oauth, pages, push, session};

pub struct Server {
    pub config: Arc<Config>,
    pub database: PgPool,
    /// The network, for the issuer.
    pub http: Client,
    /// What the issuer says of itself.
    pub discovery: Discovery,
    pub tools: mcp::Service,
    pub web_app: WebApp,
}

impl Server {
    pub fn new(config: Config, web_app: WebApp, database: PgPool) -> Result<Arc<Self>, Failure> {
        let config = Arc::new(config);
        // A server closes a connection that has no request for some seconds, and a request that is sent at that moment is
        // lost. So a request never uses a connection that was idle for more than one second.
        let http = Client::builder().pool_idle_timeout(Duration::from_secs(1));
        Ok(Arc::new(Self {
            http: http.redirect(Policy::none()).build()?,
            discovery: Discovery::default(),
            tools: mcp::service(&config, database.clone()),
            database,
            web_app,
            config,
        }))
    }
}

pub fn router(server: &Arc<Server>) -> Router {
    Router::new()
        .route("/app/{*path}", get(web_app::file))
        .route("/login", get(session::login))
        .route(CALLBACK, get(session::callback))
        .route(OAUTH_SERVER, any(oauth::authorization_server))
        .route(OAUTH_RESOURCE, any(oauth::protected_resource))
        .route(AUTHORIZE, get(oauth::authorize).post(oauth::authorize))
        .route(REGISTER, any(oauth::register))
        .route(TOKEN, any(oauth::token))
        .route(MCP, any(oauth::tools))
        .route("/push/{key}", post(push::push))
        .route("/health", get(health))
        // The pages and their actions.
        .fallback(pages::answer(server))
        .with_state(server.clone())
}

/// Says if the database answers.
async fn health(State(server): State<Arc<Server>>) -> Result<Response, Failure> {
    sqlx::query("SELECT 1").execute(&server.database).await?;
    Ok(text(StatusCode::OK, "ok"))
}

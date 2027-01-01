//! The paths that an MCP client or the issuer knows.

pub const AUTHORIZE: &str = "/authorize";
pub const CALLBACK: &str = "/callback";
pub const MCP: &str = "/mcp";
pub const REGISTER: &str = "/register";
pub const TOKEN: &str = "/token";
/// RFC 9728: what a client must know of `/mcp`.
pub const OAUTH_RESOURCE: &str = "/.well-known/oauth-protected-resource/mcp";
/// RFC 8414: what a client must know of the OAuth server.
pub const OAUTH_SERVER: &str = "/.well-known/oauth-authorization-server";

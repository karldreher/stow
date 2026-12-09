//! MCP endpoint at `POST /mcp` that serves the built-in agent skills.
//!
//! It implements the stateless Streamable HTTP transport of MCP revision
//! [`PROTOCOL_VERSION`] with single JSON responses, plus the Skills extension
//! ([`SKILLS_EXTENSION`]). There is no handshake or session: every request
//! carries its protocol version, so each one is answered on its own. Only
//! skills are served; agents use the HTTP API under `/api/v1/` for data.

use std::net::IpAddr;

use axum::Json;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use serde_json::{Value, json};

use crate::skills::{self, Skill};

/// The only MCP protocol revision this endpoint speaks.
const PROTOCOL_VERSION: &str = "2026-07-28";

/// Identifier of the MCP Skills extension.
const SKILLS_EXTENSION: &str = "io.modelcontextprotocol/skills";

/// How long clients may cache a result, in milliseconds. Skills are compiled
/// in, so they only change when the server is replaced.
const TTL_MS: u64 = 300_000;

/// Short guidance returned by `server/discover`.
const INSTRUCTIONS: &str = "stow is a local key-value server that agents use to take turns on shared resources (locks) and to agree on values (consensus). Load the stow skill before using it.";

/// MIME type of every served skill file.
const SKILL_MIME_TYPE: &str = "text/markdown";

/// `_meta` key a request uses to state its protocol revision.
const META_PROTOCOL_VERSION: &str = "io.modelcontextprotocol/protocolVersion";

/// `_meta` key under which results identify this server.
const META_SERVER_INFO: &str = "io.modelcontextprotocol/serverInfo";

/// JSON-RPC code for a body that is not JSON.
const PARSE_ERROR: i64 = -32700;

/// JSON-RPC code for a message that is not an acceptable request.
const INVALID_REQUEST: i64 = -32600;

/// JSON-RPC code for a method this server does not have.
const METHOD_NOT_FOUND: i64 = -32601;

/// JSON-RPC code for params that are missing or name something not served.
const INVALID_PARAMS: i64 = -32602;

/// MCP code for a required header that is missing or disagrees with the body.
const HEADER_MISMATCH: i64 = -32020;

/// MCP code for a protocol revision this server does not speak.
const UNSUPPORTED_VERSION: i64 = -32022;

/// A JSON-RPC error and the HTTP status it is sent with.
struct RpcError {
    /// HTTP status of the response.
    status: StatusCode,
    /// JSON-RPC error code.
    code: i64,
    /// One-sentence description.
    message: String,
    /// Extra detail some errors require, such as the supported versions.
    data: Option<Value>,
}

impl RpcError {
    /// Builds an error without `data`.
    fn new(status: StatusCode, code: i64, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
            data: None,
        }
    }

    /// [`HEADER_MISMATCH`]: a required header is missing or disagrees with the body.
    fn header_mismatch(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, HEADER_MISMATCH, message)
    }

    /// [`UNSUPPORTED_VERSION`]: the client asked for a protocol revision this server lacks.
    fn unsupported_version(requested: Option<&str>) -> Self {
        let mut err = Self::new(
            StatusCode::BAD_REQUEST,
            UNSUPPORTED_VERSION,
            "Unsupported protocol version",
        );
        err.data = Some(json!({"supported": [PROTOCOL_VERSION], "requested": requested}));
        err
    }

    /// [`INVALID_PARAMS`]: the params are missing or name something not served.
    fn invalid_params(message: impl Into<String>) -> Self {
        Self::new(StatusCode::OK, INVALID_PARAMS, message)
    }

    /// Renders the error as a JSON-RPC response for request `id`.
    fn into_response(self, id: Value) -> Response {
        let mut error = json!({"code": self.code, "message": self.message});
        if let Some(data) = self.data {
            error["data"] = data;
        }
        (
            self.status,
            Json(json!({"jsonrpc": "2.0", "id": id, "error": error})),
        )
            .into_response()
    }
}

/// Handles `POST /mcp`.
///
/// A request gets a single JSON response. A notification (no `id`) gets
/// `202 Accepted`, since this server has nothing to do with one. A
/// browser `Origin` other than a loopback one gets `403`, which stops a web
/// page from reaching the server through DNS rebinding.
pub(crate) async fn handle(headers: HeaderMap, body: Bytes) -> Response {
    if !origin_allowed(&headers) {
        return RpcError::new(
            StatusCode::FORBIDDEN,
            INVALID_REQUEST,
            "Origin is not allowed",
        )
        .into_response(Value::Null);
    }
    let request: Value = match serde_json::from_slice(&body) {
        Ok(request) => request,
        Err(_) => {
            return RpcError::new(StatusCode::BAD_REQUEST, PARSE_ERROR, "Parse error")
                .into_response(Value::Null);
        }
    };
    let Some(method) = request["method"].as_str() else {
        return RpcError::new(StatusCode::BAD_REQUEST, INVALID_REQUEST, "Invalid request")
            .into_response(Value::Null);
    };
    let Some(id) = request.get("id").cloned() else {
        return StatusCode::ACCEPTED.into_response();
    };
    match dispatch(&headers, method, &request["params"]) {
        Ok(result) => Json(json!({"jsonrpc": "2.0", "id": id, "result": result})).into_response(),
        Err(err) => err.into_response(id),
    }
}

/// Checks the transport headers, then runs `method`.
fn dispatch(headers: &HeaderMap, method: &str, params: &Value) -> Result<Value, RpcError> {
    check_version(headers, method, params)?;
    if header_str(headers, "mcp-method") != Some(method) {
        return Err(RpcError::header_mismatch(
            "Mcp-Method header is missing or does not match the request method",
        ));
    }
    match method {
        "server/discover" => Ok(complete(json!({
            "supportedVersions": [PROTOCOL_VERSION],
            "capabilities": {
                "resources": {},
                "extensions": {SKILLS_EXTENSION: {}},
            },
            "instructions": INSTRUCTIONS,
        }))),
        "skills/list" => Ok(complete(json!({
            "skills": skills::all().iter().map(skill_entry).collect::<Vec<_>>(),
        }))),
        "skills/get" => {
            let uri = uri_param(params)?;
            let skill = skills::find(uri)
                .ok_or_else(|| RpcError::invalid_params(format!("No skill at {uri}")))?;
            Ok(complete(json!({"skill": skill_entry(skill)})))
        }
        "resources/list" => Ok(complete(json!({
            "resources": skills::all().iter().map(|skill| json!({
                "uri": skill.uri,
                "name": skill.name,
                "description": skill.description,
                "mimeType": SKILL_MIME_TYPE,
                "size": skill.text.len(),
            })).collect::<Vec<_>>(),
        }))),
        "resources/read" => {
            let uri = uri_param(params)?;
            // Skill URIs are plain ASCII, so a client never needs the
            // `=?base64?...?=` header encoding to send one.
            if header_str(headers, "mcp-name") != Some(uri) {
                return Err(RpcError::header_mismatch(
                    "Mcp-Name header is missing or does not match params.uri",
                ));
            }
            let skill = skills::find(uri).ok_or_else(|| {
                let mut err = RpcError::invalid_params("Resource not found");
                err.data = Some(json!({"uri": uri}));
                err
            })?;
            Ok(complete(json!({
                "contents": [{"uri": skill.uri, "mimeType": SKILL_MIME_TYPE, "text": skill.text}],
            })))
        }
        _ => Err(RpcError::new(
            StatusCode::NOT_FOUND,
            METHOD_NOT_FOUND,
            format!("Method not found: {method}"),
        )),
    }
}

/// Checks that the request speaks [`PROTOCOL_VERSION`] in both the
/// `MCP-Protocol-Version` header and `_meta`.
///
/// Older clients open with `initialize` and no version header. They get the
/// unsupported-version error, which lists the version they need, rather than
/// a header error they cannot act on.
fn check_version(headers: &HeaderMap, method: &str, params: &Value) -> Result<(), RpcError> {
    let meta = params["_meta"][META_PROTOCOL_VERSION].as_str();
    match header_str(headers, "mcp-protocol-version") {
        None if method == "initialize" => Err(RpcError::unsupported_version(
            params["protocolVersion"].as_str(),
        )),
        None => Err(RpcError::header_mismatch(
            "MCP-Protocol-Version header is required",
        )),
        Some(version) if version != PROTOCOL_VERSION => {
            Err(RpcError::unsupported_version(Some(version)))
        }
        Some(version) if meta != Some(version) => Err(RpcError::header_mismatch(
            "MCP-Protocol-Version header does not match _meta protocolVersion",
        )),
        Some(_) => Ok(()),
    }
}

/// Adds the fields every result carries in this protocol revision.
fn complete(mut result: Value) -> Value {
    result["resultType"] = json!("complete");
    result["ttlMs"] = json!(TTL_MS);
    result["cacheScope"] = json!("public");
    result["_meta"] = json!({
        META_SERVER_INFO: {"name": "stow", "version": env!("CARGO_PKG_VERSION")},
    });
    result
}

/// The Skills extension entry for `skill`: its URI, frontmatter, and the
/// manifest of its files, which is only `SKILL.md`.
fn skill_entry(skill: &Skill) -> Value {
    json!({
        "uri": skill.uri,
        "frontmatter": {"name": skill.name, "description": skill.description},
        "resources": [{"uri": skill.uri, "digest": skill.digest, "size": skill.text.len()}],
    })
}

/// Reads the required `params.uri` string.
fn uri_param(params: &Value) -> Result<&str, RpcError> {
    params["uri"]
        .as_str()
        .ok_or_else(|| RpcError::invalid_params("params.uri is required"))
}

/// Returns header `name` as text, or `None` if absent or not visible ASCII.
fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

/// Whether the `Origin` header is absent or names a loopback host.
///
/// Non-browser MCP clients send no `Origin`. A browser always sends one, and
/// only pages served from this machine may reach the endpoint.
fn origin_allowed(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    let Some(authority) = origin.to_str().ok().and_then(|origin| {
        origin
            .strip_prefix("http://")
            .or_else(|| origin.strip_prefix("https://"))
    }) else {
        return false;
    };
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split_once(']').map_or("", |(host, _)| host),
        None => authority.split(':').next().unwrap_or_default(),
    };
    host == "localhost" || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn with_origin(origin: &'static str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::ORIGIN, HeaderValue::from_static(origin));
        headers
    }

    #[test]
    fn origin_allows_absent_and_loopback_hosts() {
        assert!(origin_allowed(&HeaderMap::new()));
        for origin in [
            "http://localhost",
            "http://localhost:7319",
            "http://127.0.0.1:7319",
            "https://127.0.0.2",
            "http://[::1]:7319",
        ] {
            assert!(origin_allowed(&with_origin(origin)), "{origin}");
        }
    }

    #[test]
    fn origin_rejects_other_hosts_and_opaque_origins() {
        for origin in [
            "http://evil.example",
            "http://evil.example:7319",
            "http://localhost.evil.example",
            "http://192.168.1.10:7319",
            "null",
            "file://",
        ] {
            assert!(!origin_allowed(&with_origin(origin)), "{origin}");
        }
    }

    #[test]
    fn complete_adds_the_cacheable_result_fields() {
        let result = complete(json!({"x": 1}));
        assert_eq!(result["resultType"], "complete");
        assert_eq!(result["ttlMs"], TTL_MS);
        assert_eq!(result["cacheScope"], "public");
        assert_eq!(result["x"], 1);
    }
}

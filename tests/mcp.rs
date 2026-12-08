//! The MCP endpoint at `POST /mcp` serves the built-in skills under protocol
//! revision 2026-07-28 and rejects requests that break the transport rules.

use std::net::SocketAddr;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use stow::cli::DEFAULT_MAX_VALUE_SIZE;
use stow::server;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

/// The protocol revision the endpoint speaks.
const VERSION: &str = "2026-07-28";

/// A running server and the means to stop it.
struct Server {
    /// Address the server listens on.
    addr: SocketAddr,
    /// Sends the shutdown signal.
    stop: oneshot::Sender<()>,
    /// The serving task.
    handle: tokio::task::JoinHandle<Result<(), server::ServerError>>,
}

impl Server {
    /// Starts a server on an ephemeral loopback port.
    async fn start() -> Self {
        let listener: TcpListener = server::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        let (stop, rx) = oneshot::channel::<()>();
        let handle = tokio::spawn(server::serve(
            listener,
            Default::default(),
            async move {
                let _ = rx.await;
            },
            DEFAULT_MAX_VALUE_SIZE,
            false,
            None,
            true,
        ));
        Self { addr, stop, handle }
    }

    /// Stops the server and waits for it to drain.
    async fn stop(self) {
        let _ = self.stop.send(());
        self.handle.await.unwrap().unwrap();
    }

    /// Sends a raw HTTP request and returns the status code and body.
    async fn raw(&self, method: &str, headers: &[(&str, &str)], body: &str) -> (u16, String) {
        let mut request = format!(
            "{method} /mcp HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\n",
            body.len()
        );
        for (name, value) in headers {
            request.push_str(&format!("{name}: {value}\r\n"));
        }
        request.push_str("\r\n");
        request.push_str(body);

        let mut stream = TcpStream::connect(self.addr).await.unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut raw = String::new();
        stream.read_to_string(&mut raw).await.unwrap();
        let (head, body) = raw.split_once("\r\n\r\n").unwrap();
        let status = head[9..12].parse().unwrap();
        (status, body.to_string())
    }

    /// Sends a well-formed request for `method` and returns the status and
    /// the parsed JSON-RPC response.
    async fn call(&self, method: &str, params: Value) -> (u16, Value) {
        let name = params["uri"].as_str().map(str::to_owned);
        let mut headers = vec![("MCP-Protocol-Version", VERSION), ("Mcp-Method", method)];
        if let Some(name) = &name {
            headers.push(("Mcp-Name", name));
        }
        let (status, body) = self
            .raw("POST", &headers, &request(method, params).to_string())
            .await;
        (status, serde_json::from_str(&body).unwrap())
    }
}

/// A JSON-RPC request with the per-request `_meta` this revision requires.
fn request(method: &str, mut params: Value) -> Value {
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": VERSION,
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params})
}

/// Lowercase `sha256:<hex>` of `text`.
fn digest(text: &str) -> String {
    let hash = Sha256::digest(text.as_bytes());
    format!(
        "sha256:{}",
        hash.iter().map(|b| format!("{b:02x}")).collect::<String>()
    )
}

#[tokio::test]
async fn discover_advertises_resources_and_the_skills_extension() {
    let server = Server::start().await;
    let (status, response) = server.call("server/discover", json!({})).await;
    server.stop().await;

    assert_eq!(status, 200);
    let result = &response["result"];
    assert_eq!(result["resultType"], "complete");
    assert_eq!(result["supportedVersions"], json!([VERSION]));
    assert!(result["capabilities"]["resources"].is_object());
    assert!(result["capabilities"]["extensions"]["io.modelcontextprotocol/skills"].is_object());
    assert_eq!(
        result["_meta"]["io.modelcontextprotocol/serverInfo"]["version"],
        env!("CARGO_PKG_VERSION")
    );
    assert!(result["ttlMs"].is_u64());
    assert_eq!(result["cacheScope"], "public");
}

#[tokio::test]
async fn listed_skills_match_the_files_read_back() {
    let server = Server::start().await;
    let (status, listed) = server.call("skills/list", json!({})).await;
    assert_eq!(status, 200);
    let skills = listed["result"]["skills"].as_array().unwrap();
    let names: Vec<_> = skills
        .iter()
        .map(|skill| skill["frontmatter"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["stow", "stow-hooks"]);

    for skill in skills {
        let uri = skill["uri"].as_str().unwrap();
        let name = skill["frontmatter"]["name"].as_str().unwrap();
        assert_eq!(uri, format!("skill://{name}/SKILL.md"));

        let (status, read) = server.call("resources/read", json!({"uri": uri})).await;
        assert_eq!(status, 200);
        let content = &read["result"]["contents"][0];
        assert_eq!(content["mimeType"], "text/markdown");
        let text = content["text"].as_str().unwrap();

        let manifest = skill["resources"].as_array().unwrap();
        assert_eq!(manifest.len(), 1);
        assert_eq!(manifest[0]["uri"], uri);
        assert_eq!(manifest[0]["digest"], digest(text));
        assert_eq!(manifest[0]["size"], text.len());

        let description = skill["frontmatter"]["description"].as_str().unwrap();
        assert!(text.starts_with(&format!(
            "---\nname: {name}\ndescription: {description}\n---\n"
        )));

        let (_, got) = server.call("skills/get", json!({"uri": uri})).await;
        assert_eq!(&got["result"]["skill"], skill);
    }

    let (_, resources) = server.call("resources/list", json!({})).await;
    server.stop().await;
    assert_eq!(
        resources["result"]["resources"].as_array().unwrap().len(),
        skills.len()
    );
}

#[tokio::test]
async fn unknown_skills_and_resources_are_invalid_params() {
    let server = Server::start().await;
    let missing = json!({"uri": "skill://missing/SKILL.md"});
    let (get_status, get) = server.call("skills/get", missing.clone()).await;
    let (read_status, read) = server.call("resources/read", missing).await;
    let (no_uri_status, no_uri) = server.call("skills/get", json!({})).await;
    server.stop().await;

    assert_eq!((get_status, &get["error"]["code"]), (200, &json!(-32602)));
    assert_eq!((read_status, &read["error"]["code"]), (200, &json!(-32602)));
    assert_eq!(read["error"]["data"]["uri"], "skill://missing/SKILL.md");
    assert_eq!(
        (no_uri_status, &no_uri["error"]["code"]),
        (200, &json!(-32602))
    );
}

#[tokio::test]
async fn unknown_methods_are_404() {
    let server = Server::start().await;
    let (status, response) = server.call("tools/list", json!({})).await;
    server.stop().await;
    assert_eq!(status, 404);
    assert_eq!(response["error"]["code"], -32601);
}

#[tokio::test]
async fn headers_must_be_present_and_match_the_body() {
    let server = Server::start().await;
    let discover = request("server/discover", json!({})).to_string();
    let read = request("resources/read", json!({"uri": "skill://stow/SKILL.md"})).to_string();
    let cases = [
        (vec![("Mcp-Method", "server/discover")], &discover),
        (vec![("MCP-Protocol-Version", VERSION)], &discover),
        (
            vec![
                ("MCP-Protocol-Version", VERSION),
                ("Mcp-Method", "skills/list"),
            ],
            &discover,
        ),
        (
            vec![
                ("MCP-Protocol-Version", VERSION),
                ("Mcp-Method", "resources/read"),
            ],
            &read,
        ),
        (
            vec![
                ("MCP-Protocol-Version", VERSION),
                ("Mcp-Method", "resources/read"),
                ("Mcp-Name", "skill://other/SKILL.md"),
            ],
            &read,
        ),
    ];
    for (headers, body) in cases {
        let (status, body) = server.raw("POST", &headers, body).await;
        let response: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(status, 400, "{headers:?}");
        assert_eq!(response["error"]["code"], -32020, "{headers:?}");
    }
    server.stop().await;
}

#[tokio::test]
async fn other_protocol_versions_get_the_supported_list() {
    let server = Server::start().await;
    let old = server
        .raw(
            "POST",
            &[
                ("MCP-Protocol-Version", "2025-11-25"),
                ("Mcp-Method", "resources/list"),
            ],
            &request("resources/list", json!({})).to_string(),
        )
        .await;
    let legacy_init = json!({
        "jsonrpc": "2.0", "id": 0, "method": "initialize",
        "params": {"protocolVersion": "2025-11-25", "capabilities": {}},
    });
    let init = server.raw("POST", &[], &legacy_init.to_string()).await;
    server.stop().await;

    for ((status, body), requested) in [(old, "2025-11-25"), (init, "2025-11-25")] {
        let response: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(status, 400);
        assert_eq!(response["error"]["code"], -32022);
        assert_eq!(response["error"]["data"]["supported"], json!([VERSION]));
        assert_eq!(response["error"]["data"]["requested"], requested);
    }
}

#[tokio::test]
async fn notifications_are_accepted_without_a_body() {
    let server = Server::start().await;
    let notification = json!({"jsonrpc": "2.0", "method": "notifications/cancelled"});
    let (status, body) = server.raw("POST", &[], &notification.to_string()).await;
    server.stop().await;
    assert_eq!(status, 202);
    assert!(body.is_empty());
}

#[tokio::test]
async fn foreign_browser_origins_are_forbidden() {
    let server = Server::start().await;
    let body = request("server/discover", json!({})).to_string();
    let headers = |origin| {
        [
            ("MCP-Protocol-Version", VERSION),
            ("Mcp-Method", "server/discover"),
            ("Origin", origin),
        ]
    };
    let (evil, _) = server
        .raw("POST", &headers("http://evil.example"), &body)
        .await;
    let (local, _) = server
        .raw("POST", &headers("http://localhost:7319"), &body)
        .await;
    server.stop().await;
    assert_eq!(evil, 403);
    assert_eq!(local, 200);
}

#[tokio::test]
async fn malformed_bodies_and_other_methods_are_rejected() {
    let server = Server::start().await;
    let (parse, _) = server.raw("POST", &[], "not json").await;
    let (get, _) = server.raw("GET", &[], "").await;
    let (delete, _) = server.raw("DELETE", &[], "").await;
    server.stop().await;
    assert_eq!(parse, 400);
    assert_eq!(get, 405);
    assert_eq!(delete, 405);
}

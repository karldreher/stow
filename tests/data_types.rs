//! End-to-end test: many kinds of data survive a round trip unchanged, whether
//! they are written and read over plain HTTP or with the `stow` binary.
//!
//! The samples straddle the size at which the server starts compressing values
//! and include data that compresses well, barely, and not at all. HTTP requests
//! are made with `ureq`, so they share no code with the `stow` client they are
//! checked against.

#![cfg(unix)]

use std::io::Write;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

/// Path to the compiled `stow` binary.
const STOW: &str = env!("CARGO_BIN_EXE_stow");

/// Largest value the server accepts, so that the biggest samples fit.
const MAX_VALUE_SIZE: usize = 1024 * 1024;

/// Longest value that is also passed as a command-line argument or in a query
/// string, both of which have length limits well below [`MAX_VALUE_SIZE`].
const MAX_ARGUMENT_LEN: usize = 8 * 1024;

/// A named value to round-trip. The name doubles as the key.
struct Sample {
    /// Key to store the value under.
    name: &'static str,
    /// The exact bytes that must come back.
    bytes: Vec<u8>,
}

impl Sample {
    /// The value as text, if it is valid UTF-8.
    fn text(&self) -> Option<&str> {
        std::str::from_utf8(&self.bytes).ok()
    }

    /// The value as a command-line argument, if it can be one: arguments
    /// cannot hold NUL bytes, and this test only passes UTF-8 ones.
    fn argument(&self) -> Option<&str> {
        self.text()
            .filter(|text| text.len() <= MAX_ARGUMENT_LEN && !text.contains('\0'))
    }
}

/// `len` pseudo-random bytes, the same on every run.
fn noise(len: usize) -> Vec<u8> {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect()
}

/// `pattern` repeated and cut to exactly `len` bytes.
fn fill(pattern: &[u8], len: usize) -> Vec<u8> {
    pattern.iter().copied().cycle().take(len).collect()
}

/// Every sample the tests round-trip.
fn samples() -> Vec<Sample> {
    let sample = |name, bytes: Vec<u8>| Sample { name, bytes };
    let text = |name, pattern: &str, times: usize| sample(name, pattern.repeat(times).into_bytes());
    let every_byte: Vec<u8> = (0..=255).collect();
    vec![
        // Text
        text("empty", "", 0),
        text("short-ascii", "hello", 1),
        text("number", "-12345.6789e10", 1),
        text("whitespace", " \t\r\n ", 400),
        text("trailing-newlines", "line\n\n\n", 1),
        text("json-small", r#"{"status":"done","ok":true,"n":null}"#, 1),
        sample(
            "json-large",
            serde_json::to_vec(
                &(0..100)
                    .map(|i| serde_json::json!({"task": i, "state": "queued", "tags": ["a", "b"]}))
                    .collect::<Vec<_>>(),
            )
            .unwrap(),
        ),
        text(
            "csv-crlf",
            "id,name,note\r\n1,\"a, b\",\"say \"\"hi\"\"\"\r\n",
            60,
        ),
        text(
            "xml",
            "<task id=\"1\"><state>done &amp; dusted</state></task>\n",
            40,
        ),
        text(
            "log-lines",
            "2026-01-01T00:00:00Z ERROR build failed: exit 1\n",
            80,
        ),
        text(
            "source-code",
            "fn main() {\n\tprintln!(\"{}\", 'x');\n}\n",
            60,
        ),
        text(
            "url-metacharacters",
            "a=1&b=2+3%20#frag?x;y /z|$HOME`id`'\"\\ ",
            50,
        ),
        text(
            "unicode",
            "héllo wörld 漢字 かな 👩🏽‍💻 e\u{301} \u{200b}\u{feff} ",
            40,
        ),
        text("base64", "SGVsbG8sIHdvcmxkIQ+/9j4AAQSkZJRg==", 80),
        // Either side of the size where compression starts
        sample("size-1023", fill(b"abcdefg ", 1023)),
        sample("size-1024", fill(b"abcdefg ", 1024)),
        sample("size-1025", fill(b"abcdefg ", 1025)),
        // Binary
        sample("every-byte", every_byte.clone()),
        sample("every-byte-large", every_byte.repeat(64)),
        sample("nul-bytes", vec![0; 4096]),
        sample("invalid-utf8", fill(&[0xff, 0xfe, 0x80, b'a', 0xc3], 3000)),
        sample(
            "png-like",
            [b"\x89PNG\r\n\x1a\n".as_slice(), &noise(5000)].concat(),
        ),
        sample(
            "gzip-like",
            [&[0x1f, 0x8b, 0x08], noise(5000).as_slice()].concat(),
        ),
        sample("random", noise(64 * 1024)),
        sample("half-random", [fill(b"ok ", 8192), noise(8192)].concat()),
        // The largest value stow accepts
        sample("max-text", fill(b"the quick brown fox ", MAX_VALUE_SIZE)),
        sample("max-random", noise(MAX_VALUE_SIZE)),
    ]
}

/// Runs `command` with `input` on its stdin and collects its output.
fn pipe(command: &mut Command, input: &[u8]) -> Output {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|err| panic!("cannot run {command:?}: {err}"));
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

/// A `stow serve` child process, killed on drop.
struct Server {
    /// The running process.
    child: Child,
    /// Address it listens on.
    addr: SocketAddr,
}

impl Server {
    /// Starts `stow serve` on a free port, optionally with a save file, and
    /// waits until it accepts connections.
    fn start(save_file: Option<&Path>) -> Self {
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let mut command = Command::new(STOW);
        command
            .args(["-q", "serve", "--port", &port.to_string()])
            .args(["--max-value-size", &MAX_VALUE_SIZE.to_string()]);
        if let Some(path) = save_file {
            command.arg("--save-file").arg(path);
        }
        let child = command.spawn().unwrap();
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let deadline = Instant::now() + Duration::from_secs(10);
        while TcpStream::connect(addr).is_err() {
            assert!(Instant::now() < deadline, "stow did not start listening");
            std::thread::sleep(Duration::from_millis(20));
        }
        Self { child, addr }
    }

    /// Stops the server with SIGINT, so that it writes its save file.
    fn interrupt(mut self) {
        let signalled = Command::new("kill")
            .args(["-INT", &self.child.id().to_string()])
            .status()
            .unwrap();
        assert!(signalled.success());
        assert!(self.child.wait().unwrap().success(), "unclean shutdown");
    }

    /// Runs `stow <args>` against this server with `input` on stdin.
    fn stow(&self, args: &[&str], input: &[u8]) -> Output {
        pipe(
            Command::new(STOW)
                .args(args)
                .env("STOW_ADDR", self.addr.to_string()),
            input,
        )
    }

    /// Sends one HTTP request and returns the status and response body.
    ///
    /// `if_value` is added to the query string, URL-encoded. `body` is sent
    /// byte for byte with `PUT` and `POST`, and a `POST` body is declared as
    /// JSON.
    ///
    /// # Panics
    ///
    /// Panics if the request cannot be completed, including a response cut
    /// short of its declared length, or if `method` is not one stow serves.
    fn http(
        &self,
        method: &str,
        path: &str,
        if_value: Option<&str>,
        body: &[u8],
    ) -> (u16, Vec<u8>) {
        // Error statuses are results the tests assert on, and a proxy set in
        // the environment must not intercept loopback requests.
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .proxy(None)
            .build()
            .into();
        let url = format!("http://{}{path}", self.addr);
        let query = if_value.map(|value| ("if_value", value));
        let response = match method {
            "GET" => agent.get(&url).query_pairs(query).call(),
            "DELETE" => agent.delete(&url).query_pairs(query).call(),
            "PUT" => agent.put(&url).query_pairs(query).send(body),
            "POST" => agent
                .post(&url)
                .query_pairs(query)
                .content_type("application/json")
                .send(body),
            other => panic!("unsupported method {other}"),
        };
        let mut response = response.unwrap_or_else(|err| panic!("{method} {path}: {err}"));
        let status = response.status().as_u16();
        let body = response.body_mut().read_to_vec().unwrap();
        (status, body)
    }

    /// Asserts that `stow <args>` was refused because the condition did not
    /// hold. The exit code alone is not enough, since a command-line usage
    /// error also exits 2.
    fn assert_stow_conflict(&self, args: &[&str]) {
        let output = self.stow(args, b"");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{stderr}");
        assert!(stderr.contains("requested condition"), "{stderr}");
    }

    /// Asserts that HTTP and `stow get` both return exactly `sample`.
    fn assert_stored(&self, sample: &Sample, written_by: &str) {
        let name = sample.name;
        let (status, body) = self.http("GET", &format!("/api/v1/get/{name}"), None, b"");
        assert_eq!(status, 200, "{name} written by {written_by}");
        assert_same(&body, sample, written_by, "HTTP");

        let get = self.stow(&["get", name], b"");
        assert_eq!(get.status.code(), Some(0), "{name} written by {written_by}");
        assert_same(&get.stdout, sample, written_by, "stow get");
    }

    /// Deletes `key` so the next writer starts from nothing.
    fn clear(&self, key: &str) {
        assert_eq!(self.stow(&["del", key], b"").status.code(), Some(0));
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Compares bytes, reporting where they first differ instead of printing
/// values that can be a megabyte long.
fn assert_same(actual: &[u8], sample: &Sample, written_by: &str, read_by: &str) {
    let expected = &sample.bytes;
    assert!(
        actual == expected,
        "{}: written by {written_by}, read by {read_by}: expected {} bytes, got {}, \
         first difference at {:?}",
        sample.name,
        expected.len(),
        actual.len(),
        actual.iter().zip(expected).position(|(a, b)| a != b),
    );
}

/// Writes every sample each way it can be written, and reads it back with both
/// HTTP and `stow get`.
///
/// The writers are an HTTP `PUT`, `stow set` from stdin, `stow set` with an
/// argument (short text only), and a JSON `POST` (UTF-8 only).
/// Every read must match the sample byte for byte. UTF-8 samples must also be
/// unchanged under `format=json`, and the others must be refused with 406.
#[test]
fn every_data_type_round_trips_between_http_and_the_cli() {
    let server = Server::start(None);
    for sample in samples() {
        let name = sample.name;
        let set_path = format!("/api/v1/set/{name}");

        let (status, _) = server.http("PUT", &set_path, None, &sample.bytes);
        assert_eq!(status, 200, "{name}");
        server.assert_stored(&sample, "HTTP PUT");
        server.clear(name);

        let set = server.stow(&["set", name, "-"], &sample.bytes);
        assert_eq!(set.status.code(), Some(0), "{name}");
        server.assert_stored(&sample, "stow set from stdin");
        server.clear(name);

        if let Some(argument) = sample.argument() {
            let set = server.stow(&["set", "--", name, argument], b"");
            assert_eq!(set.status.code(), Some(0), "{name}");
            server.assert_stored(&sample, "stow set argument");
            server.clear(name);
        }

        let json_get = format!("/api/v1/get/{name}?format=json");
        if let Some(text) = sample.text() {
            let request = serde_json::json!({"key": name, "value": text}).to_string();
            let (status, _) = server.http("POST", "/api/v1/set", None, request.as_bytes());
            assert_eq!(status, 200, "{name}");
            server.assert_stored(&sample, "HTTP POST");
            let (status, body) = server.http("GET", &json_get, None, b"");
            assert_eq!(status, 200, "{name}");
            let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert!(
                json["value"] == text,
                "{name}: format=json changed the value"
            );
        } else {
            server.stow(&["set", name, "-"], &sample.bytes);
            assert_eq!(server.http("GET", &json_get, None, b"").0, 406, "{name}");
        }
        server.clear(name);
    }
}

/// Checks conditional writes and deletes for every text sample short enough to
/// pass as an argument.
///
/// A value one byte longer, or differing only in its last character, must be
/// rejected by `stow set`, `stow del`, HTTP `PUT`, and HTTP `DELETE`, and must
/// leave the stored value untouched. The exact value must be accepted by all
/// four, and by `stow get --wait-for value=`.
#[test]
fn conditions_match_every_text_type_exactly_from_http_and_the_cli() {
    let server = Server::start(None);
    let samples = samples();
    for sample in &samples {
        let Some(value) = sample.argument() else {
            continue;
        };
        let name = sample.name;
        // One byte longer, and (unless empty) the same length with a
        // different last character.
        let mut near_misses = vec![format!("{value}!")];
        if let Some((last, character)) = value.char_indices().next_back() {
            let other = if character == '?' { "!" } else { "?" };
            near_misses.push(format!("{}{other}", &value[..last]));
        }
        let set_path = format!("/api/v1/set/{name}");
        let delete_path = format!("/api/v1/delete/{name}");
        server.stow(&["set", name, "-"], &sample.bytes);

        for wrong in &near_misses {
            let guard = format!("--if-value={wrong}");
            server.assert_stow_conflict(&["set", &guard, name, "new"]);
            server.assert_stow_conflict(&["del", &guard, name]);
            let (status, _) = server.http("PUT", &set_path, Some(wrong), b"new");
            assert_eq!(status, 409, "{name}: HTTP PUT");
            let (status, _) = server.http("DELETE", &delete_path, Some(wrong), b"");
            assert_eq!(status, 409, "{name}: HTTP DELETE");
        }
        server.assert_stored(sample, "stow set, after rejected writes");

        let wait = format!("value={value}");
        let get = server.stow(&["get", name, "--wait-for", &wait, "--timeout", "5"], b"");
        assert_eq!(get.status.code(), Some(0), "{name}: stow get --wait-for");
        assert_same(&get.stdout, sample, "stow set", "stow get --wait-for");

        let guard = format!("--if-value={value}");
        let set = server.stow(&["set", &guard, "--", name, value], b"");
        assert_eq!(set.status.code(), Some(0), "{name}: stow set");
        let (status, _) = server.http("PUT", &set_path, Some(value), &sample.bytes);
        assert_eq!(status, 200, "{name}: HTTP PUT");
        let (status, _) = server.http("DELETE", &delete_path, Some(value), b"");
        assert_eq!(status, 200, "{name}: HTTP DELETE");

        server.stow(&["set", name, "-"], &sample.bytes);
        let del = server.stow(&["del", &guard, name], b"");
        assert_eq!(del.status.code(), Some(0), "{name}: stow del");
    }
}

/// Stores every sample, stops the server with SIGINT so it writes its save
/// file, and starts a new one from that file.
///
/// Each sample must read back byte for byte with both HTTP and `stow get`.
#[test]
fn every_data_type_survives_a_restart_through_the_save_file() {
    let dir = std::env::temp_dir().join(format!("stow-data-types-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let save_file = dir.join("state.bin");
    let samples = samples();

    let server = Server::start(Some(&save_file));
    for sample in &samples {
        let set = server.stow(&["set", sample.name, "-"], &sample.bytes);
        assert_eq!(set.status.code(), Some(0), "{}", sample.name);
    }
    server.interrupt();

    let server = Server::start(Some(&save_file));
    for sample in &samples {
        server.assert_stored(sample, "stow set before a restart");
    }
    drop(server);
    let _ = std::fs::remove_dir_all(&dir);
}

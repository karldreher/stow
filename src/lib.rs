//! stow: a minimal local in-memory key-value server for process coordination.
//!
//! # Architecture
//!
//! Control flows in one direction: [`cli`] → [`server`] → [`store`]. The
//! client subcommands branch off after [`cli`] and talk to a running server
//! over HTTP instead.
//!
//! - [`cli`] parses command-line arguments into typed structs.
//! - [`client`] implements `get`, `set`, `del`, `keys`, `lock`, and `unlock`
//!   as HTTP requests against a running server, including the polling loops
//!   behind `get --wait-for` and `lock --wait`.
//! - [`server`] binds a loopback TCP listener and serves the HTTP/JSON API
//!   under `/api/v1/`.
//! - `mcp` answers `POST /mcp`, serving the agent skills in `skills` over
//!   the Model Context Protocol.
//! - `packed` compresses large values while they are held in memory.
//! - [`persist`] reads and writes the optional `--save-file`.
//! - `skills` compiles the `SKILL.md` files under `skills/` into the binary.
//! - [`store`] holds the key-value state in memory.
//!
//! # Concurrency model
//!
//! The binary runs on a single-threaded tokio runtime (`current_thread`).
//! Concurrency comes from async I/O. The store sits behind one lock, so
//! every mutation is serialized and therefore linearizable.
//!
//! # Extension points
//!
//! - New routes are added to [`server::router`].
//! - `--save-file` is loaded in `main` before binding and saved from
//!   [`server::on_shutdown`].
//! - New client subcommands add a variant to [`cli::Command`] and a function in
//!   [`client`].
//! - A new served skill is a `skills/<name>/SKILL.md` added to the list in
//!   `skills`.
//! - `--openapi` adds a route in [`server::router`] and a flag in
//!   [`cli::ServeArgs`].

#![deny(missing_docs)]
#![deny(rustdoc::broken_intra_doc_links)]
#![warn(clippy::missing_docs_in_private_items)]

pub mod cli;
pub mod client;
mod mcp;
mod packed;
pub mod persist;
pub mod server;
mod skills;
pub mod store;

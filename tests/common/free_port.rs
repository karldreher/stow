//! Port picking for tests that start `stow serve` as a child process.

use std::net::TcpListener;

/// Returns a port that is free at the time of the call.
pub fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

# Installing stow

This guide gets the `stow` binary onto macOS or Linux, then runs it in the background. The service files are in this directory, so you copy them into place instead of typing them out.

## Install the binary

Pick the target that matches your machine:

| Machine | Target |
|---------|--------|
| Mac, Apple silicon | `aarch64-apple-darwin` |
| Mac, Intel | `x86_64-apple-darwin` |
| Linux, x86_64 | `x86_64-unknown-linux-musl` |
| Linux, arm64 | `aarch64-unknown-linux-musl` |

Then download the latest release and install it. This example is for Apple silicon:

```sh
TARGET=aarch64-apple-darwin
VERSION=$(curl -fsSLI -o /dev/null -w '%{url_effective}' https://github.com/karldreher/stow/releases/latest | sed 's/.*v//')

curl -fsSLO https://github.com/karldreher/stow/releases/download/v$VERSION/stow-$VERSION-$TARGET.tar.gz
tar -xzf stow-$VERSION-$TARGET.tar.gz
sudo install -m 755 stow-$VERSION-$TARGET/stow /usr/local/bin/stow
```

Each release also lists a `SHA256SUMS` file if you want to verify the download. On macOS, a browser download may be blocked the first time you run it. This clears the block:

```sh
sudo xattr -d com.apple.quarantine /usr/local/bin/stow
```

To build from source instead, run `cargo install --git https://github.com/karldreher/stow`. That installs to `~/.cargo/bin/stow`, so change the path in the service file you use.

Check that it works with `stow --version`.

## Run it in the background

Pick **one** setup. Each links to a folder with the service file, the install commands, and notes on how it works. Two servers can't share a port, so the second one would fail to start.

| Setup | Starts | Runs as | Needs `sudo` |
|-------|--------|---------|--------------|
| [Linux (systemd)](linux/) | At login | You | No |
| [macOS (launchd)](macos/) | At login | You | No |

Both run as you by default, which suits your own machine. For a server or a machine nobody logs in to, each folder's README has a short "Run it system-wide" section. It starts stow at boot instead, and uses a systemd system service or a LaunchDaemon.

To set up several machines, or to install the binary and the service in one step, use the [Ansible role](ansible/). It does the Linux user service or the macOS LaunchAgent, depending on the machine.

> **A note on access:** stow has no passwords or permissions. By default it only accepts connections from the same machine, but every user and process on that machine can read and change every key. Please don't store secrets in it.

## Change settings

Settings are flags on `stow serve`, such as `--port 8080`. `stow serve --help` lists them all. Each folder's README shows where flags go in its service file.

| Flag | Default | What it does |
|------|---------|--------------|
| `--port` | `7319` | Port to listen on |
| `--host` | `127.0.0.1` | Address to listen on |
| `--max-value-size` | `1024` | Largest value, in bytes (up to 1 MiB) |
| `--save-file` | off | File that keeps data across restarts |
| `--silent` | off | Hide startup and shutdown messages |

If you change the port, tell the client commands where to look, for example in your shell profile:

```sh
export STOW_ADDR=127.0.0.1:8080
```

Be careful with `--host`. Anything other than a loopback address lets other machines on the network read and change your data, with no password.

## Keep data across restarts

By default stow keeps everything in memory, and it's gone when the server stops. With `--save-file <PATH>`, stow reads the file when it starts and writes it when it's asked to stop.

The file is written **only** on a clean stop. If the server crashes, is force-killed, or the machine loses power, you lose the changes made since it last started. See [USAGE.md](../USAGE.md#save-file) for what happens with a missing or damaged file.

Each folder's README has the exact flag and path to use. The save-file path has to be somewhere the service is allowed to write, which is why it differs between setups.

## Upgrade

Install the new version the same way as before, then restart the service. Without a save file, restarting clears your data.

## If something goes wrong

Check the service's messages first, using the log command for your setup.

- **The port is already in use.** Another server, often a `stow serve` you started by hand, has it. Stop that one, or choose another `--port`.
- **Client commands exit with code 3.** They can't reach the server. Check that it's running, and that `STOW_ADDR` matches its port.
- **The service can't find or run `stow`.** Run `which stow` and put that full path in the service file.

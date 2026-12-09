# macOS (launchd)

launchd is the macOS counterpart to systemd. This runs stow as a **LaunchAgent**: it runs as you, starts when you log in, and needs no `sudo` to set up. The service is described in [`com.github.karldreher.stow.plist`](com.github.karldreher.stow.plist):

- `ProgramArguments` is the command to run, one `<string>` per word.
- `RunAtLoad` starts it as soon as it's loaded.
- `KeepAlive` with `SuccessfulExit` set to `false` restarts it if it fails, and leaves it stopped if it exits cleanly.
- `StandardErrorPath` is where stow's startup and shutdown messages go.

launchd doesn't expand `~` or `$HOME`, so the log path holds a `__HOME__` placeholder. The `sed` in the install step fills in your home directory as it copies the file.

For a Mac that runs unattended, see [Run it system-wide](#run-it-system-wide) below.

Before you start, [install the binary](../INSTALLATION.md#install-the-binary) to `/usr/local/bin/stow`. If it lives somewhere else, change the path in `ProgramArguments`.

## Install

Run these from this directory:

```sh
mkdir -p ~/Library/LaunchAgents ~/Library/Logs
sed "s|__HOME__|$HOME|" com.github.karldreher.stow.plist \
  > ~/Library/LaunchAgents/com.github.karldreher.stow.plist
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/com.github.karldreher.stow.plist
```

## Operate

To see whether it's running and to read its messages:

```sh
launchctl print gui/$(id -u)/com.github.karldreher.stow
tail ~/Library/Logs/stow.log
```

To restart it, or to apply a change to the file, unload it and load it again. If the second command reports an error, wait a moment and run it once more:

```sh
launchctl bootout gui/$(id -u)/com.github.karldreher.stow
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/com.github.karldreher.stow.plist
```

`bootout` stops stow with SIGTERM, so it shuts down cleanly. Prefer it to `launchctl kickstart -k`, which may kill the process without giving it the chance to save.

## Change settings

Give each flag and each value its own `<string>` inside `ProgramArguments`. See [the settings section](../INSTALLATION.md#change-settings) for the list of flags.

```xml
<string>serve</string>
<string>--port</string>
<string>8080</string>
```

To keep data across restarts, add `--save-file` and a path. stow creates missing folders, and spaces in the path are fine. Replace `YOU` with your user name, because launchd won't expand `$HOME` here either:

```xml
<string>--save-file</string>
<string>/Users/YOU/Library/Application Support/stow/stow.bin</string>
```

The file is written only on a clean stop. See [the persistence section](../INSTALLATION.md#keep-data-across-restarts) for what that means.

## Remove

```sh
launchctl bootout gui/$(id -u)/com.github.karldreher.stow
rm ~/Library/LaunchAgents/com.github.karldreher.stow.plist
```

## Run it system-wide

A **LaunchDaemon** runs one server for the whole Mac and starts at boot, before anyone logs in. Every user on the Mac can then read and change every key, because stow has no passwords.

1. In the plist, follow the two "LaunchDaemon only" comments: add `UserName` set to `nobody`, and use `/var/log/stow.log` for the log path.
2. Install it with `sudo`. The log file has to exist first, and `nobody` has to be able to write to it. There is no `__HOME__` to fill in, so a plain copy works:

```sh
sudo cp com.github.karldreher.stow.plist /Library/LaunchDaemons/
sudo touch /var/log/stow.log
sudo chown nobody /var/log/stow.log
sudo launchctl bootstrap system /Library/LaunchDaemons/com.github.karldreher.stow.plist
```

Use `sudo launchctl print system/com.github.karldreher.stow` to check on it, and `bootout` then `bootstrap` to restart it. To remove it, run `sudo launchctl bootout system/com.github.karldreher.stow` and delete the plist and the log file.

To keep data, `nobody` needs a folder it can write to: `sudo mkdir -p /usr/local/var/stow && sudo chown nobody /usr/local/var/stow`. Then use `--save-file /usr/local/var/stow/stow.bin`.

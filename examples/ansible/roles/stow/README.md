# stow

Installs the `stow` binary from a GitHub release and runs it in the background as you. It has no dependencies on other roles or collections, so you can copy this folder into any project.

| System | What it sets up |
|--------|-----------------|
| Linux | A systemd user service, `~/.config/systemd/user/stow.service` |
| macOS | A LaunchAgent, `~/Library/LaunchAgents/com.github.karldreher.stow.plist` |

Any other system stops the play with a message saying there is no release for it.

## What it does

1. Installs the release for this system and processor into `stow_install_dir`, after checking its checksum. If that version is already installed, nothing is downloaded.
2. Writes the service file from a template.
3. Enables the service and starts it. On Linux, systemd does this. On macOS, the role loads the agent with `launchctl bootstrap`.
4. Restarts stow if the binary or the service file changed. Both platforms stop it with SIGTERM, so it shuts down cleanly and writes its save file first.

Running the role again changes nothing when nothing has changed.

## Variables

| Variable | Default | What it does |
|----------|---------|--------------|
| `stow_version` | the current release, set in `defaults/main.yml` | Release to install, without the leading `v`. Change it to upgrade. |
| `stow_install_dir` | `~/.local/bin` | Where the binary goes. A folder in your home directory needs no `sudo`. |
| `stow_save_file` | empty | File that keeps data across restarts. Empty means stow stays in memory only. |
| `stow_args` | `[]` | Extra flags for `stow serve`, one list item per word. |
| `stow_linux_linger` | `false` | Linux only. Keeps the service running after you log out, and starts it at boot. |

For example, to listen on another port and keep data across restarts:

```yaml
- role: stow
  vars:
    stow_args: ["--port", "8080"]
    stow_save_file: "{{ ansible_facts['user_dir'] }}/.local/state/stow/stow.bin"
```

The save file is written only on a clean stop, so a crash loses changes made since the last start.

## Notes

- **Linux needs a login session.** The role talks to your systemd user manager, so run it from a normal login, not from a bare `sudo` shell or a cron job with no session.
- **Logs.** On Linux, read them with `journalctl --user -u stow`. On macOS, they are in `~/Library/Logs/stow.log`.
- **Windows and other systems.** Not supported.

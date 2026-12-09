# Linux (systemd)

This runs stow as a systemd **user service**: it runs as you, starts when you log in, and needs no `sudo`. The unit file is [`stow.service`](stow.service). It starts `stow serve` in the foreground and restarts it if it fails. systemd stops it with SIGTERM, which is the signal stow shuts down cleanly on.

For a server or a machine nobody logs in to, see [Run it system-wide](#run-it-system-wide) below.

Before you start, [install the binary](../INSTALLATION.md#install-the-binary) to `/usr/local/bin/stow`. If it lives somewhere else, change the path on the `ExecStart` line.

## Install

Run these from this directory:

```sh
mkdir -p ~/.config/systemd/user
cp stow.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now stow
```

A user service stops when you log out. To keep it running, and to start it at boot, run `loginctl enable-linger "$USER"`.

## Operate

```sh
systemctl --user status stow
journalctl --user -u stow
systemctl --user restart stow
```

After you edit the unit file, copy it into place again and run `systemctl --user daemon-reload` before you restart.

## Change settings

Add flags to the `ExecStart` line, for example `ExecStart=/usr/local/bin/stow serve --port 8080`. See [the settings section](../INSTALLATION.md#change-settings) for the list.

To keep data across restarts, add `--save-file`. stow creates missing folders, and `%h` is your home directory:

```ini
ExecStart=/usr/local/bin/stow serve --save-file %h/.local/state/stow/stow.bin
```

The file is written only on a clean stop. See [the persistence section](../INSTALLATION.md#keep-data-across-restarts) for what that means.

## Remove

```sh
systemctl --user disable --now stow
rm ~/.config/systemd/user/stow.service
systemctl --user daemon-reload
```

## Run it system-wide

A system service runs one server for the whole machine and starts at boot. Every user on the machine can then read and change every key, because stow has no passwords.

1. In `stow.service`, uncomment the lines marked "System service only" and switch `WantedBy` to `multi-user.target`. They run the server as a temporary user with no special rights, and limit what it can touch.
2. Install it with `sudo`, and drop `--user` from every command above:

```sh
sudo cp stow.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now stow
```

Logs are in `sudo journalctl -u stow`. To remove it, run `sudo systemctl disable --now stow` and delete the file.

A service can't read your home directory, so install the binary to `/usr/local/bin`. To keep data, the sandbox needs a place it may write. Add `StateDirectory=stow` under `[Service]` and use `--save-file /var/lib/stow/stow.bin`.

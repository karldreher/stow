# Linux (systemd)

This runs stow as a systemd **user service**: it runs as you, starts when you log in, and needs no `sudo`. The unit file is [`stow.service`](stow.service). It starts `stow serve` in the foreground and restarts it if it fails.

Before you start, [install the binary](../INSTALLATION.md#install-the-binary) to `~/.local/bin/stow`. If it lives somewhere else, change the path on the `ExecStart` line.

## Install

Run these from this directory:

```sh
mkdir -p ~/.config/systemd/user
cp stow.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now stow
```

A user service starts when you log in and stops when you log out.

## Operate

```sh
systemctl --user status stow
journalctl --user -u stow
systemctl --user restart stow
```

After you edit the unit file, copy it into place again and run `systemctl --user daemon-reload` before you restart.

## Remove

```sh
systemctl --user disable --now stow
rm ~/.config/systemd/user/stow.service
systemctl --user daemon-reload
```

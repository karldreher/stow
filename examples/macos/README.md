# macOS (launchd)

[`com.github.karldreher.stow.plist`](com.github.karldreher.stow.plist) is a LaunchAgent that runs stow as you. [Install the binary](../INSTALLATION.md#install-the-binary) first.

For how launchd works, see Apple's [script management with launchd](https://support.apple.com/guide/terminal/script-management-with-launchd-apdc6c1077b-5d5d-4d35-9c19-60f2397b2369/mac) and [Creating Launch Daemons and Agents](https://developer.apple.com/library/archive/documentation/MacOSX/Conceptual/BPSystemStartup/Chapters/CreatingLaunchdJobs.html).

## Install

Run these from this directory:

```sh
mkdir -p ~/Library/LaunchAgents ~/Library/Logs
cp com.github.karldreher.stow.plist ~/Library/LaunchAgents/
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/com.github.karldreher.stow.plist
```

## Operate

Check on it and read its messages:

```sh
launchctl print gui/$(id -u)/com.github.karldreher.stow
tail ~/Library/Logs/stow.log
```

To restart it, unload it and load it again:

```sh
launchctl bootout gui/$(id -u)/com.github.karldreher.stow
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/com.github.karldreher.stow.plist
```

## Remove

```sh
launchctl bootout gui/$(id -u)/com.github.karldreher.stow
rm ~/Library/LaunchAgents/com.github.karldreher.stow.plist
```

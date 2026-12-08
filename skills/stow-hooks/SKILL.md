---
name: stow-hooks
description: Set up Claude Code hooks that use the local stow server so parallel sessions take turns on a command, such as tests, builds, migrations, or deploys, without being asked each time. The hooks fail open, so Claude keeps working when stow is down. Use when the user wants sessions or agents to wait for each other automatically, to serialize a command across sessions, or to configure hooks for stow.
---

# stow-hooks

This skill sets up Claude Code hooks that take a stow lock before a matching command runs and release it afterwards. Every session in the project then takes turns on that command automatically.

The hooks **fail open**. If stow is down, not installed, or the wait runs out, the command still runs, just without the lock. A hook never blocks Claude. This matters because Claude Code treats a hook that exits with code 2 as "block this tool call", and stow itself uses exit 2 to mean "someone else holds the lock". The script below turns every outcome into exit 0.

For lock rules and stow commands, see the `stow` skill.

## Steps

1. **Ask the user three things** if they have not said already:
   - Which command should take turns? For example `npm test` or `cargo build`.
   - What lock key should it use? Keys look like `lock/<resource>`, such as `lock/tests`, and are at most 32 bytes.
   - Where should the hooks go? Use `.claude/settings.local.json` for this user and project only (the default), `.claude/settings.json` to share with the team, or `~/.claude/settings.json` for every project.

2. **Write the hook script** to `.claude/hooks/stow-hook.sh` in the project, exactly as shown, and make it executable with `chmod +x .claude/hooks/stow-hook.sh`.

   ```sh
   #!/bin/sh
   # Claude Code hook for stow. It always exits 0, so it never blocks Claude.
   # Usage: stow-hook.sh lock <key> <ttl-seconds> [wait-seconds]
   #        stow-hook.sh unlock <key>
   #        stow-hook.sh release-all
   sid=$(sed -n 's/.*"session_id" *: *"\([^"]*\)".*/\1/p' | head -n 1)
   owner="claude-${sid:-unknown}"
   case "$1" in
     lock) stow lock "$2" --ttl "$3" --owner "$owner" --wait --timeout "${4:-300}" ;;
     unlock) stow unlock "$2" --owner "$owner" ;;
     release-all)
       for key in $(stow keys --prefix lock/); do
         stow del "$key" --if-value "$owner"
       done ;;
   esac >/dev/null 2>&1
   exit 0
   ```

   The owner token is built from the session ID that Claude Code passes on stdin. That lets the release hook prove it owns the lock.

3. **Add the hooks to the settings file.** If the file already exists, read it and merge these entries into its `hooks` object. Keep every existing hook. Replace `npm test*` with the user's command pattern and `lock/tests` with their key.

   ```json
   {
     "hooks": {
       "PreToolUse": [
         {
           "matcher": "Bash",
           "hooks": [
             {
               "type": "command",
               "if": "Bash(npm test*)",
               "command": "\"$CLAUDE_PROJECT_DIR\"/.claude/hooks/stow-hook.sh lock lock/tests 900",
               "timeout": 310,
               "statusMessage": "Waiting for the stow lock"
             }
           ]
         }
       ],
       "PostToolUse": [
         {
           "matcher": "Bash",
           "hooks": [
             {
               "type": "command",
               "if": "Bash(npm test*)",
               "command": "\"$CLAUDE_PROJECT_DIR\"/.claude/hooks/stow-hook.sh unlock lock/tests",
               "timeout": 10
             }
           ]
         }
       ],
       "PostToolUseFailure": [
         {
           "matcher": "Bash",
           "hooks": [
             {
               "type": "command",
               "if": "Bash(npm test*)",
               "command": "\"$CLAUDE_PROJECT_DIR\"/.claude/hooks/stow-hook.sh unlock lock/tests",
               "timeout": 10
             }
           ]
         }
       ],
       "SessionEnd": [
         {
           "hooks": [
             {
               "type": "command",
               "command": "\"$CLAUDE_PROJECT_DIR\"/.claude/hooks/stow-hook.sh release-all",
               "timeout": 10
             }
           ]
         }
       ]
     }
   }
   ```

   Hooks in `~/.claude/settings.json` apply to every project. In that case, put the script in `~/.claude/hooks/` and use that full path instead of `"$CLAUDE_PROJECT_DIR"/.claude/hooks/`.

4. **Check the numbers:**
   - The TTL (`900` above) must be longer than the slowest run of the command. If the command runs longer than the TTL, the lock frees itself and another session may start.
   - The wait (the optional fourth argument, 300 seconds by default) must be shorter than the hook's `timeout` (`310` above). Otherwise Claude Code cancels the hook before stow gives up.

5. **Test the script** without Claude Code. With stow running, each line should print nothing and exit 0:

   ```sh
   echo '{"session_id":"test"}' | .claude/hooks/stow-hook.sh lock lock/tests 60 5; echo "exit $?"
   stow get lock/tests
   echo '{"session_id":"test"}' | .claude/hooks/stow-hook.sh unlock lock/tests; echo "exit $?"
   ```

   `stow get` should print `claude-test` while the lock is held. Then ask the user to review the new hooks in `/hooks`.

## What each hook does

| Hook | When it runs | What it does |
|------|--------------|--------------|
| `PreToolUse` | Before a matching command | Waits for the lock, then lets the command run. Gives up after the wait and runs the command anyway. |
| `PostToolUse` | After the command succeeds | Releases the lock. |
| `PostToolUseFailure` | After the command fails | Releases the lock. |
| `SessionEnd` | When the session ends | Releases any lock this session still holds. |

## Limits

- A command started with `run_in_background` finishes its tool call right away, so the lock is released before the command is done. Leave background runs out of the pattern, or tell the user.
- Subagents share their parent session's ID, so they share one owner token. They still take turns with each other, because a held lock cannot be taken again until it is released.
- Never make a stow hook exit 2, and never set `"onFailure": "block"`. Either one would turn a stow outage into blocked work.

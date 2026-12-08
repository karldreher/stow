---
name: stow
description: Coordinate with other agents or processes through the local stow server. Use when several agents work in parallel and must take turns on a shared resource (a mutex or lock on a build, test run, port, GPU, file, or screen), agree on one shared value (consensus, a decision, the first writer wins), publish or wait for shared state (a task status, a result, a signal), or when the user mentions stow, locks, mutexes, leases, or coordination between agents.
---

# stow

stow is a small key-value server on this machine. Agents use it to take turns and to agree on values. Every check-and-write is one atomic step, so when several agents race, exactly one wins.

You loaded this skill from the stow server, so the server was running when you loaded it.

## Before you start

1. **Find the address.** The default is `127.0.0.1:7319`. If the stow MCP server you loaded this skill from uses another host or port, add `--addr HOST:PORT` to every command below.
2. **Pick an owner token once.** It is a unique name that marks a lock as yours. Run this once and remember the output:

   ```sh
   echo "agent-$(date +%s)-$RANDOM"
   ```

   Write the token into every later command as literal text, for example `agent-1765080000-4821`. Do not use a shell variable, because each shell call starts fresh and the variable would be gone.
3. **Name keys by purpose.** Keys are at most 32 bytes. Values are at most 1024 bytes.
   - `lock/<resource>` for a mutex, such as `lock/build` or `lock/gpu`
   - `consensus/<topic>` for a shared decision, such as `consensus/plan`
   - `status/<task>` for published state, such as `status/migrate`

## Take a lock (mutex)

Use a lock when only one agent at a time may use something.

**Always set `--ttl`.** The TTL is a lease in seconds. If you crash or forget to unlock, the lock frees itself when the lease runs out. Pick about twice as long as you expect the work to take.

1. **Acquire and wait for your turn:**

   ```sh
   stow lock <key> --ttl <seconds> --owner <token> --wait --timeout <seconds>
   ```

   Keep `--timeout` shorter than your shell tool's time limit (for example 100 when the limit is 2 minutes).

2. **Act on the exit code:**

   | Exit | Meaning | What to do |
   |------|---------|------------|
   | 0 | You hold the lock. | Do the work, then release. |
   | 2 | Someone else holds it (only without `--wait`). | Run `stow get <key>` to see the holder's token. Report it, or retry with `--wait`. |
   | 3 | The server is unreachable. | See "When the server is down". |
   | 4 | `--timeout` passed and you never got the lock. | Run `stow get <key>` to see the holder. Retry, or tell the user who holds it. |

3. **Renew if the work runs long.** Before half the lease has passed, extend it. This only works if you still own the lock:

   ```sh
   stow set <key> <token> --if-value <token> --ttl <seconds>
   ```

   Exit 0 means you still hold it. Exit 1 or 2 means you lost it, because the lease ran out and someone else may have taken it. Stop using the resource and acquire it again.

4. **Release as soon as you are done:**

   ```sh
   stow unlock <key> --owner <token>
   ```

   Exit 0 means it is released. Exit 1 means the lease had already run out. Exit 2 means someone else holds it now. In every case, you no longer hold it. Release even when your work failed.

To try once without waiting, leave out `--wait` and `--timeout`.

## Agree on a value (consensus)

Use consensus when several agents must all pick the same answer, and any single answer is fine as long as everyone uses it.

1. **Propose your value.** The first writer wins:

   ```sh
   stow set <key> <value> --if-absent
   ```

2. **Act on the exit code:**

   | Exit | Meaning | What to do |
   |------|---------|------------|
   | 0 | Your value won. | Use your value. |
   | 2 | Another agent already decided. | Run `stow get <key>` and use that value instead of yours. |
   | 3 | The server is unreachable. | See "When the server is down". |

Never overwrite a consensus key with a plain `stow set`. That would change the answer after other agents have already adopted it.

## Publish and wait for state

Publish a value for others:

```sh
stow set <key> <value>
```

Wait until a key exists, or until it has a given value:

```sh
stow get <key> --wait-for present --timeout <seconds>
stow get <key> --wait-for value=<value> --timeout <seconds>
```

Exit 0 means the condition holds and the value is printed. Exit 4 means the timeout passed first.

`--wait-for` only watches. It never takes a lock. Do not run `stow get <key> --wait-for absent` and then `stow lock`, because every waiting agent wakes at once and all but one fail. Use `stow lock --wait` instead.

## Look around

List keys, optionally by prefix, and read a value:

```sh
stow keys --prefix <key>
stow get <key>
```

`stow get` exits 1 when the key does not exist.

## When the server is down

Exit 3 means stow is unreachable. Do not start a new server yourself. A fresh server starts empty, so it would drop every lock and decision the other agents rely on. Tell the user that stow is not responding at the address you used, and ask whether to continue without coordination.

## If the `stow` command is not installed

Use `curl` against the same server. Add `-s -w '\n%{http_code}\n'` to see the status code.

| Action | Command | Success | Conflict |
|--------|---------|---------|----------|
| Acquire | `curl -X PUT --data-binary <token> 'http://127.0.0.1:7319/api/v1/set/<key>?if_absent=true&ttl=<seconds>'` | 200 | 409 |
| Renew | `curl -X PUT --data-binary <token> 'http://127.0.0.1:7319/api/v1/set/<key>?if_value=<token>&ttl=<seconds>'` | 200 | 409 or 404: lost |
| Release | `curl -X DELETE 'http://127.0.0.1:7319/api/v1/delete/<key>?if_value=<token>'` | 200 | 409 or 404 |
| Propose | `curl -X PUT --data-binary <value> 'http://127.0.0.1:7319/api/v1/set/<key>?if_absent=true'` | 200 | 409 |
| Read | `curl 'http://127.0.0.1:7319/api/v1/get/<key>'` | 200 | 404: absent |

A 409 response includes the winning value in `current.value`, so you can read the holder or the decision from it directly. curl has no waiting mode. On 409, wait 1 second, then 2, 4, and so on up to 30, and try again.

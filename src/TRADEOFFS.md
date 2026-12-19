# Tradeoffs — the shell layer

Decisions here were contested. The code shows *what* `src/monom` and the bindings do; this file records *why* the losing option lost.

Every entry answers the same standing question the constitution poses: *is there a technical reason this cannot be in Go?* Where the answer turned out to be "no", the logic moved and is not documented here.

---

## An absent `run` hook and a silent one are the same thing

**Chosen:** the `run` hook's exit code selects the behavior, and exit 0 with empty stdout means "fall back to the user's original args" — whether the hook is missing entirely or present and declining.

| hook result | `monom()` does |
| --- | --- |
| exit 0, empty stdout | use `"$@"` unchanged |
| exit 0, non-empty stdout | pass the output to `mnmd pack --split` |
| non-zero exit | forward the hook's stderr, return its exit code, do not exec |

**Rejected:** a sentinel exit code (e.g. 127, or a monom-specific 64) meaning "I don't implement this hook."

**Why.** The constitution requires hooks to be free of ceremony: an author adds one by implementing its arm and omits it by not implementing it. A config file that has no `run` case in its `case` statement falls through and exits 0 with no output — that is the natural shape of "did nothing," and it costs the author nothing to produce. Requiring a sentinel would mean every config file has to know about a protocol before it can decline to participate in it, which is precisely the registration step monom promises not to have.

Non-zero is treated as a real failure rather than a decline for the same reason: an author who exits non-zero did so deliberately, so surfacing it imposes no ceremony on anyone who didn't.

**What it costs.** A hook that is genuinely broken in a way that still exits 0 — a typo'd variable expanding to nothing — is indistinguishable from a hook that declined, and `monom` proceeds with the untransformed args. There is no diagnostic for this; `MONOM_DEBUG_LOG` is the only way to see it.

---

## The hook's output is split by `mnmd pack`, not by the shell

**Chosen:** a run hook's output goes to `mnmd pack --split "$hook_out"` (and `mnmd filter --split` for the group listing), which splits it on whitespace and takes every word literally.

**Rejected:** splitting it in the shell, either bare (`mnmd pack $hook_out`) or through an array (`words=($(printf '%s' "$hook_out"))`).

**Why.** zsh does not word-split an unquoted expansion (`SH_WORD_SPLIT` is off), so the bare form hands pack one word in zsh. The array splits in both shells, but bash also expands globs in the result and zsh does not. A hook printing `rel*` ran `release` in bash when only that file matched, ran `release` with the argument `release-notes` when both did, and was `command not found` in zsh. The same hook behaved differently per shell and per working directory. Go splits once, the same way for both.

The split is needed at all because of an asymmetry in the hook contract: `run` *receives* argv but can only *emit* a flat stdout stream, and it is allowed to change the argument count — that is the point of aliasing.

**What it costs.** pack has a second input form, and with it a second output form: after hook output it prints the arguments themselves, one per line, because the shell no longer holds the words to count into. A word in hook output still cannot contain whitespace.

---

## The group listing comes from `_monom_complete | filter`, not from `pack`

**Chosen:** on pack's exit 3, `_monom_list_group` re-runs `_monom_complete | mnmd filter <tokens> ""` to produce the `available:` line.

**Rejected:** having pack print the children it already has, saving a subprocess on a path that has already failed.

**Why.** Detailed in `internal/pack/TRADEOFFS.md` — the short version is that the filesystem's children and the surface tree's children are allowed to differ, and a listing that contradicts `monom <group> <Tab>` is worse than a slower one. The trailing `""` is what tells `filter` to drill into the level rather than prefix-match it.

---

## `exec` runs in a subshell

**Chosen:** `( exec "$pack_out" )`.

**Rejected:** a bare `exec "$pack_out"`.

**Why.** `monom()` is a shell *function* running in the user's interactive session. A bare `exec` replaces that session's process with the command — the terminal exits when the command finishes. The subshell contains the replacement.

**What it costs.** One extra fork per command invocation, and `monom` can no longer be used to replace the current shell deliberately. The exec inside the subshell is still worth keeping: it avoids a second fork for the command itself.

---

## The `debug` hook is queried on every invocation

**Chosen:** `_setup_monom` runs `_monom_cfg debug` unconditionally, on both the Tab path and the execution path, and exports the result as `MONOM_DEBUG_LOG` when it names a writable file.

**Rejected:** querying it only when logging is already enabled, or caching the result for the session.

**Why.** The hook's most valuable use is turning logging *on* for one project while the global switch is off — so gating the query on the global switch would disable the feature's main purpose. Caching would break the moment the user `cd`s to another project, which is the normal way to use a per-project setting.

The precedence — a valid local path overrides the global value, an invalid one falls back to it — exists so that a broken hook degrades to the user's explicit global choice rather than to silence.

**What it costs.** One unconditional subprocess spawn per invocation, including every Tab press, plus one append-probe when the hook prints a path. The config file is opaque, so running it is the only way to discover whether it defines `debug` at all. This is the same attempt-and-fallback cost model as the `run` hook, and it is the largest fixed cost monom imposes on the completion path.

**Why the diagnostics differ by path.** An invalid hook warns on stderr during execution but only reaches `_monom_log` during completion — the completion handlers call `_setup_monom 2>/dev/null` precisely because stderr mid-Tab corrupts the prompt line. Same rule as `internal/filter/TRADEOFFS.md`.

---

## Writability is probed in a subshell

`( : >> "$debug_candidate" ) 2>/dev/null` rather than a direct redirect. `:` is a POSIX special builtin, so a redirection failure on it aborts the *calling* shell — which here is the user's interactive session. The subshell absorbs the abort. This is a correctness requirement, not a style choice.

---

## The fallback to default discovery lives in the shell

**Chosen:** `_monom_complete` runs `_monom_cfg complete` and, only when it prints nothing, runs `mnmd discover`.

**Rejected:** (a) `mnmd filter` running discovery itself when its stdin is empty, and (b) `mnmd discover` running the `complete` hook and falling back internally.

**Why.** (a) would save a process, but it turns filter — a pure function of `(stdin, args)` that must never fail — into something that walks the filesystem, and the group listing and `mnmd check` would each need their own copy of the same fallback. (b) is the "mnmd spawns the user config" design that `internal/filter/TRADEOFFS.md` already rejected. The fallback is the same attempt-and-fallback shape as the `run` hook's, which also lives in `monom()`: one `[ -n ]` test. It adds no process to a project whose hook answers, and in a zero-config project `mnmd discover` takes the place of the hook the author did not write, so the pipeline stays at two processes.

**What it costs.** A `complete` hook that is broken in a way that prints nothing gets default discovery instead of an empty list, silently. `mnmd check` shows which one ran (`(default discovery)` in its summary).

---

## `_monom_cfg` checks for a shebang before running the config

**Chosen:** `_monom_cfg` executes `$_MONOM_USER_CONFIG` only if it is an executable regular file whose first line starts with `#!`; otherwise it returns 0 with no output.

**Rejected:** running whatever is there, as before, or deciding the config's shape once in Go.

**Why.** The config can now be absent, empty, or declarative. Running an absent one fails with 127, which `monom()` would report as a failing `run` hook. Worse, bash and zsh run a shebang-less executable file as a shell script, so a declarative config with the execute bit set would have each declared path executed as a command. Go cannot make this decision without adding a subprocess to every hook call (`_setup_monom` short-circuits and never calls `mnmd` when the root is pinned), so the check is two builtins: a test and a `read`. `internal/config` applies the same rule, so the shell and `mnmd check` agree on what a hook script is.

**What it costs.** One file read per hook call. A hook script must start with a shebang, which every runnable script already does.

---

## The project variables are saved and restored, not declared `local`

**Chosen:** `_monom_scoped` records whether `_MONOM_PROJECT_ROOT`, `_MONOM_USER_CONFIG` and `MONOM_DEBUG_LOG` were set and to what, runs the invocation, then assigns or unsets each one back.

**Rejected:** `local _MONOM_PROJECT_ROOT="$_MONOM_PROJECT_ROOT"` (and the same for the others) at the top of `monom()` and the completion functions, letting the shell restore them on return.

**Why.** Before either, `_setup_monom` exported the discovered root into the interactive session, so the next `monom` took it for a pin and ran the first project's commands after a `cd`. `local` fixes that in zsh but not in bash: when the variable arrives as a prefix assignment, the alias form `_MONOM_PROJECT_ROOT=/path monom`, bash keeps the pin in the session after the function returns. Every later `monom` then runs that project's commands. An explicit restore behaves the same in both shells.

**What it costs.** Three variables restored by hand, so a new one `_setup_monom` exports has to be added to `_monom_scoped` too. A variable the user set but did not export comes back exported.

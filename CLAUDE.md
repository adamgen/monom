# CLAUDE.md — AI Working Guide

Read these documents in order before making any changes:

1. `constitution.md` — governing principles. Every task must be validated against it.
2. `architecture.md` — current intended architecture: binary interface, shell files, data flow.
3. `terminology.md` — canonical term definitions. Use these exactly when naming anything.

Before changing the behavior of a package, also read the `TRADEOFFS.md` beside it, if one exists.

---

## Spelling & Casing

The project name is **monom** — always lowercase, even at the start of a sentence.

---

## How This Repo Documents Itself

monom is **not** spec-driven. There are no specification documents, no change proposals, and no task files. Do not create them, and do not ask for them before starting work.

The governing rule is the constitution's *Documentation Is Load-Bearing or Absent*. In practice:

| Where | Holds | Example |
| --- | --- | --- |
| The code and its tests | All behavior, structure, and contract | What `filter.Filter` returns for a given input |
| `constitution.md` | Invariants that resolve conflicts before they're argued | "Go owns logic, shell owns surface" |
| `architecture.md` | The intended shape, and the interfaces between parts | The `run` hook's exit-code contract |
| `terminology.md` | Names | What "command packing" means |
| `<dir>/TRADEOFFS.md` | Contested decisions, next to the code implementing them | Why `filter` never exits non-zero |
| `BACKLOG.md` | Intended, unstarted work — one entry, no ceremony | `mnmd args` |
| `INSTALL.md` | The procedure an agent follows to install monom on a user's machine | Verifying the rc line loads in an interactive shell |

### When to write a `TRADEOFFS.md` entry

Only when a decision was **genuinely contested**: a real alternative existed, and the reason it lost is not obvious from reading the outcome. The bar is "a competent contributor would otherwise 'fix' this, or would re-litigate it from scratch."

Each entry states four things:

1. **Chosen** — what the code does.
2. **Rejected** — the specific alternative, concretely enough to recognize.
3. **Why** — the reasoning, including the failure mode the rejected option produces.
4. **What it costs** — the price of the choice. An entry with no cost is usually not a tradeoff.

Do **not** write an entry for a decision with no real alternative, for restating what the code does, or for a preference. If you find yourself explaining *what* rather than *why*, delete it and improve the code instead.

### When to touch a canonical document

Add to `architecture.md` when a new part, interface, or data-flow path exists that a reader could not infer from any single package. Add to `constitution.md` only for an invariant — and note that changing the required user config interface needs an explicit amendment. Add to `terminology.md` when a new domain term enters use.

Keep contracts in `architecture.md` and rationale in `TRADEOFFS.md`. Do not duplicate one into the other; a second copy will drift.

### When to touch `BACKLOG.md`

Add an entry when work is identified but not being started now — a few sentences of intent and why it matters. Remove the entry when the work lands or is abandoned. Backlog entries are not commitments and carry no design.

---

## Temporary Files

The `tmp/` directory at the repo root is for scratch and temporary files (scratch scripts, intermediate output, log dumps, throwaway fixtures). Its contents are git-ignored (only `tmp/.gitkeep` is tracked, so the folder always exists).

- Write any temporary or throwaway files here instead of cluttering the repo root or source directories.
- Never rely on anything in `tmp/` persisting or being committed — treat it as disposable.
- Do not add real project artifacts (source, tests, config) here.

---

## Testing

Run everything with `make check`. See `make help` for the full target list. `tests/README.md` is the guide to writing tests, including the declarative case format.

### Conventions

- The e2e suite is the declarative cases: `tests/cases/<area>.yaml`, one file per surface (`mnmd_<subcommand>.yaml`, `monom_<area>.yaml`, `mnmd.yaml` for the binary itself), run in bash and zsh by the Go test `TestCases` (`tests/harness/cases_test.go`, run by `make test-cases`). It is the specification of monom's behavior and is independent of the implementation language: the runner only builds `bin/mnmd` with `./build.sh` and drives shells. `tests/harness` is a separate Go module holding the test-only dependencies (yaml.v3, creack/pty, vt10x); the root `go.mod` stays dependency-free, so never add them there. Each case is an `input` line, an `action` (`enter`, `tab`, or `keys` for real Tab presses in an interactive shell in a pseudo-terminal), and the expected result (`expect`, or `line`/`candidates` for keys); the project is a fixture (`root:`) or a temp directory the case declares (`files:`). The harness validates the YAML strictly.
- Go unit tests: `*_test.go`, colocated with the file they test, only for what no case can reach.
- `TestInstallScript` (`tests/harness/install_test.go`) tests `install.sh` and `build.sh dist` against a local fake release; it is distribution, not monom's CLI surface.

### What to test where

| What | Tool |
|---|---|
| What a user sees after typing a `monom`/`mnmd` line and pressing Enter: stdout and stderr, exit code, error messages | Declarative `enter` case |
| `mnmd` subcommands called directly, stdin streams (`printf … \| mnmd filter`), files a command writes (`mnmd install; cat .zshrc`), debug logs | Declarative `enter` case, using shell in `input` |
| Env var integration (`_MONOM_PROJECT_ROOT`, `_MONOM_USER_CONFIG`, `MONOM_CHECK_ROOT_CONTENTS`, `MONOM_DEBUG_LOG`, `MONOM_ACTIVE`) | Declarative case with `env:` |
| Completion candidates in a real shell environment | Declarative `tab` case |
| What the line editor does on Tab (inserted text, listing, zsh menu) | Declarative `keys` case |
| Internal edge cases no CLI input reaches (e.g. a directory the user cannot read, slice aliasing) | Go unit test |

**Test each scenario once, and e2e when it can be.** If a behavior is observable from the CLI, it is a case; a Go unit test of the same scenario is a duplicate. Do not test that a function or registration *exists*: a `tab` case fails when completion is not registered, and every `enter` case fails if sourcing `src/monom` prints anything.

Tests are documentation. When a behavior is subtle, the test name is where you say so — not a comment restating the assertion.

### Fixtures and temp projects

`fixtures/demo-project/` is a complete, runnable example project; point cases at it rather than building an ad-hoc tree. `fixtures/brownfield-project/` routes commands through a command map (`monom-map.json`) beside a native tree command, and `fixtures/map-variants/*` each hold one broken map. `fixtures/hooks-project/` adds a `run` hook (an alias and a deliberate failure) and an empty command group. `fixtures/zero-config-project/` has no monom config file and one executable per discovery-gate outcome, and `fixtures/zero-config-variants/*` are small projects that each have a different monom file (empty, declarations, strict severity, `discover.hide`, suffix stripping, hook scripts). Cases select a fixture with `root:`. A fixture without a monom file resolves to this repository's git root unless the case pins it with `env: {_MONOM_PROJECT_ROOT: "{root}"}`. Fixtures are never written to.

Use `files:` instead of a fixture for a project only one case needs (a single broken `monom-map.json`), and for a project a committed fixture cannot be: outside any project or git repo, holding a `.git` entry, or one the case writes to (`mnmd install`, debug logs). The case runs in a fresh temp directory with exactly those files. Use a fixture when several cases share the project.

---

## Common Tasks

### Build and check

```
make help     # list all targets
make build    # compiles bin/mnmd via ./build.sh (version-stamped; build.sh needs only Go)
make dist     # ./build.sh dist: the release tarballs + checksums.txt in dist/
make check    # build + gofmt + go vet + go test + the e2e cases + shellcheck
```

### Add a mnmd subcommand

Current subcommands: `filter`, `root`, `pack`, `discover`, `check`, `install`, `map`, `version`.

1. Add or update the logic package under `internal/<subcommand>/`; add a `*_test.go` only for edge cases no CLI input reaches
2. Wire the dispatch in `cmd/mnmd/main.go` and add the subcommand to `usage()`
3. Return errors that carry their exit code — use `cli.WrapError` or a type embedding the registry's codes; never call `os.Exit` with a literal
4. Add or update `tests/cases/mnmd_<subcommand>.yaml` covering stdin, args, stdout, stderr, exit codes, and env var integration
5. Document the contract in `architecture.md`; if a design alternative was rejected, add a `TRADEOFFS.md` entry in the package
6. Run `make check`

### Change shell behavior

Shell files exist only where Go is technically impossible. Before adding a line to `src/`, answer the constitution's question — *is there a technical reason this cannot be in Go?* — and if the answer is no, put it in Go.

`src/TRADEOFFS.md` records the shell-layer decisions that are load-bearing (zsh word-splitting, the `exec` subshell, the writability probe). Read it before editing `src/monom`; several lines there look redundant and are not.

### Fix spurious shellcheck errors in the IDE

`.vscode/settings.json` uses `"*": "shellscript"` as a catch-all. Any new file type without a more specific entry will be treated as a shell script, causing the IDE's shellcheck extension to report false errors (e.g. SC2148 "shebang missing") on non-shell files.

When a file gets a spurious shellcheck error in the editor, add an explicit language association to `.vscode/settings.json`:

```json
"Makefile": "makefile"
```

Do not add a shebang or `# shellcheck shell=` directive to non-shell files — fix the association instead.

---

## Validation Checklist

Before completing any task:

- [ ] No logic added to shell files
- [ ] No new subprocess roundtrips on the completion or run path
- [ ] Declarative cases added or updated if CLI behavior changed
- [ ] Go unit tests only for what no case can reach, and none duplicating a case
- [ ] `make check` passes
- [ ] No new required subcommands added to the user config interface (amendment required — see `constitution.md`)
- [ ] Terminology from `terminology.md` used consistently (do not redefine terms inline)
- [ ] No prose written that restates what the code says
- [ ] Any rejected design alternative recorded in the relevant `TRADEOFFS.md`, with its cost
- [ ] `architecture.md` updated if a contract or interface changed
- [ ] `INSTALL.md` updated if building, `install.sh`, `mnmd install`, the install layout, or shell loading changed (`install.sh` is served at https://monom.dev/install.sh; the site build copies the repo-root file, so edit only that one)

# Tests

`make check` runs everything: `go vet`, Go unit tests, the declarative cases, and shellcheck. `make help` lists the narrower targets.

The declarative cases are the end-to-end suite and the specification of monom's behavior. They say nothing about the implementation language: the runner builds `bin/mnmd` with `./build.sh`, sources `src/monom` into real shells and compares what a user would see. To hold another implementation to them, point `MONOM_TREE` at a directory laid out like a release, with `bin/mnmd` (stamped `v0.0.0-cases`) and `src/monom`; the runner then skips the build:

```sh
MONOM_TREE=/path/to/other-build make test-cases
```

`make test-cases-rust` does this for the Rust port in `rust/`.

| The test is… | Write a… | Where |
| --- | --- | --- |
| anything observable from outside: a line typed, then Enter or Tab, and what the user sees; `mnmd` subcommands called directly; stdin streams; files a command writes; env vars | **declarative case** | `tests/cases/*.yaml` |
| an internal edge case no CLI input can reach | Go unit test | `*_test.go` next to the code |
| `install.sh` and `build.sh dist` against a fake release | `TestInstallScript` | `tests/harness/install_test.go` |

An `enter` case's `input` is a shell line, but each case tests **one** `monom` or `mnmd` invocation. Shell around it is only for what the schema cannot say: setup `files:` can't do (`cd`, `ln -s`, `chmod`), feeding stdin (`printf … | mnmd filter`), and reading back what the command wrote (`mnmd install && cat .zshrc`). Join steps with `&&`, never `;`: the case's exit status is the last command's, so a `;` hides a failure before it. Two invocations are two cases. Don't test that something merely exists (a function, a completion registration): the cases that use it already fail without it.

---

## Declarative cases

`TestCases` (`tests/harness/cases_test.go`) loads every `tests/cases/*.yaml` file and runs each case as a Go subtest per shell, named `TestCases/<file>/<case>/<shell>`. Each subtest starts a fresh `bash --norc --noprofile` or `zsh --no-rcs`, `cd`s into the project root, sources `src/monom` like a user's rc file does, and then either runs the line (**enter**) or triggers the real completion function the bindings registered for its first word (**tab**). **keys** cases go further: they type into a real interactive shell in a pseudo-terminal and press Tab (see [Real key presses](#real-key-presses-action-keys)).

```sh
make test-cases                                          # all case files
CASES=tests/cases/monom_run.yaml make test-cases         # one file (space-separate several)

# Or use go test inside the harness module. -run matches subtest names, with
# spaces as _. CASES paths are relative to the repo root.
cd tests/harness
go test -count=1 -run 'TestCases/monom_run/' .
go test -count=1 -run 'TestCases/monom_run/single-token_command_runs/zsh' -v .
```

A shell that isn't installed is skipped (`t.Skip`), so the cases still run on a machine without zsh.

### A case file

```yaml
# Suite config: the project root (relative to the repo root) and the shells
# to run every case in.
root: fixtures/demo-project
shells: [bash, zsh]

cases:
  - name: trailing space drills into a group
    input: "monom infra "
    action: tab
    expect: [cloud, local]

  - name: a group lists its children instead of running anything
    input: monom infra
    action: enter
    exit: 1
    expect: |
      monom: 'infra' is a command group
      available: cloud, local

# Groups start from the suite config and override it for their cases.
groups:
  - name: hooks
    root: fixtures/hooks-project
    cases:
      - name: run hook expands an alias into multiple tokens
        input: monom dbm
        action: enter
        expect: ran db/migrate
```

A **keys** case (from `tests/cases/monom_keys.yaml`):

```yaml
  - name: tab completes a unique prefix and adds a space
    input: monom in
    action: keys
    tabs: 1
    line: "monom infra "     # the edit buffer after the Tab presses
    candidates: []           # optional: nothing listed on screen
```

### Schema

**File (suite) level**

| Key | Required | Meaning |
| --- | --- | --- |
| `root` | `root` or `files`, unless every group (or case, for `files`) sets one | Project root the cases run in, relative to the repo root. Must be a directory. Put new projects under `fixtures/`. Commands run inside the fixture, so fixtures must not be written to. |
| `files` | | A temp project instead of a fixture: see [Temp projects](#temp-projects-files). |
| `shells` | no, default `[bash, zsh]` | Shells to run every case in. Each case becomes one test per shell. |
| `env` | no | Environment variables to set in the case's shell, as `NAME: value`. See [Environment](#environment) and [Placeholders](#placeholders). |
| `cases` | `cases` and/or `groups` | List of cases that use the suite config. |
| `groups` | `cases` and/or `groups` | List of groups. |

**Group**

| Key | Required | Meaning |
| --- | --- | --- |
| `name` | yes | Shown in validation errors. |
| `root` or `files`, `shells` | no | Override the suite config for this group's cases only. Setting one of `root` and `files` replaces the other. |
| `env` | no | Merged over the suite's `env`, name by name. |
| `cases` | yes | The group's cases. |

**Case**

| Key | Required | Meaning |
| --- | --- | --- |
| `name` | yes | What the behavior is. Unique within the file; it becomes the test function name. |
| `input` | yes | The CLI line as typed. Quote it when whitespace matters: for tab, `"monom infra "` (drill into `infra`) and `monom infra` (complete the word `infra`) are different cases. |
| `action` | yes | `enter` runs the line. `tab` calls the completion function for the end of the line. `keys` types the line into an interactive shell and presses Tab. |
| `expect` | enter (or `stdout`/`stderr`), tab | For **enter**, a string with what the user sees. Use a `\|` block scalar for several lines; trailing newlines are dropped, and `""` means no output. For **tab**, a list of candidates, with `[]` for none. Candidates are always read as strings, so `[yes, 10]` means the words `yes` and `10`. |
| `stdout`, `stderr` | no | enter only, instead of `expect`: each stream on its own. An omitted one is expected empty. Use them whenever which stream a line goes to is part of the contract. |
| `exit` | no | enter only. The expected exit status, 0–255. Defaults to `0`, so a command that fails has to say so. |
| `match` | no | enter and tab. `exact` (the default) or `normalized`. |
| `env` | no | Merged over the group's (or suite's) `env`, name by name. |
| `files` | no | This case gets its own temp project, replacing the group's `root` or `files`. |
| `tabs` | keys | How many times to press Tab after the input: 1–3. |
| `line` | keys | The line editor's buffer afterwards, compared exactly. Quote it to keep a trailing space. |
| `candidates` | no | keys only. The completion listing on screen, compared as a set; `[]` means nothing is listed. Omit it to check only `line`. |

Message text is exact, so a case freezes the wording it expects. Expect only text monom itself composes, never a message from the language runtime or the OS (a decoder's error, a syscall's `not a directory`): a second implementation could not reproduce it.

Validation is strict, and happens before any test runs. Unknown keys, missing required keys, duplicate case names, a bad `action`/`match`/`exit`/`tabs`/shell, an `env` that isn't a `NAME: string` mapping, a key that doesn't apply to the action (e.g. `expect` on a keys case), a `root` that is not a directory inside the repo, `root` and `files` at the same level, a `files` path that is absolute, `.` or leaves the project, a file that another path would need as a directory, `expect` together with `stdout`/`stderr`, and an `expect` of the wrong shape each fail `TestCases` under `invalid case files:`, one `<file>:<line>: [group "<g>": ]case "<name>": <problem>` line per problem. Every problem in every selected file is listed, not just the first.

### Temp projects (`files`)

`files:` maps paths to contents. The case runs in a fresh temporary directory (symlinks resolved, as `mnmd` prints paths) holding exactly those files, created again for every case and shell:

```yaml
- name: a reserved name is rejected
  files:
    monom: ""                                           # a regular file
    monom-map.json: '{"db": {"complete": "x.sh"}}'
    deploy: {executable: true, content: "#!/bin/sh\n"}  # mode 755
    .git/:                                              # an empty directory
  input: mnmd map complete
  action: enter
  exit: 1
  expect: 'mnmd map: key "complete" at "db" is reserved for future per-command hooks'
```

`files: {}` is an empty directory outside any project or git repository, which is how the "no project root" cases get one; this assumes no `monom` file or `.git` in the system temp directory's parents.

Fixtures are the runnable example projects (`demo-project`, `brownfield-project`, `hooks-project`, `zero-config-project`) and the `zero-config-variants/*` several case files share. Everything else is inline `files:`: a project only one case or group needs, and one a fixture can't be (outside the repo, with a `.git` entry, or written to by the case).

### Placeholders

`{root}` (the absolute project root: the fixture, or the temp directory), `{repo}` (the absolute repository root) and `{tree}` (the implementation under test: `{repo}`, or `MONOM_TREE`) are replaced in `input`, `expect`, `stdout`, `stderr`, `line`, `candidates`, `env` values, and `files` contents. Use `{tree}` for paths of the implementation (`source "{tree}/src/monom"`), `{repo}` for fixtures. Quote a value that starts with one: `expect: "{root}/release"`, since YAML reads a bare `{` as a mapping.

### Environment

Every case starts from your environment with the monom variables removed (`_MONOM_PROJECT_ROOT`, `_MONOM_USER_CONFIG`, `MONOM_DEBUG_LOG`, `MONOM_ACTIVE`, `MONOM_CHECK_ROOT_CONTENTS`); keys cases start from an almost empty one. In both, the tree's `bin/` comes first on `PATH`, as `install.sh`'s `~/.local/bin/mnmd` link does for a user, so a fixture's hook script can run `mnmd` (the `mnmd()` function `src/monom` defines does not reach a hook's subprocess). `env:` adds variables on top, at the suite, group or case level:

```yaml
groups:
  - name: no monom file
    root: fixtures/zero-config-project
    env:
      _MONOM_PROJECT_ROOT: "{root}"   # pin the root, as an alias would
    cases:
      - name: a fresh project without a monom file only warns and exits 0
        input: mnmd check
        action: enter
        expect: ...
      - name: MONOM_CHECK_ROOT_CONTENTS=error makes root-contents an error
        env:
          MONOM_CHECK_ROOT_CONTENTS: error
        ...
```

Two uses come up:

- **Pinning the root.** Root resolution walks up to the nearest `monom` file and falls back to the git root. A fixture without a `monom` file therefore resolves to *this repository* unless the case pins `_MONOM_PROJECT_ROOT`. Fixtures that have a `monom` file need no pin.
- **User-level settings**, such as `MONOM_CHECK_ROOT_CONTENTS`.

Values are strings and are set literally, apart from the [placeholders](#placeholders).

### How it runs

- The harness is its own Go module, `tests/harness` (`github.com/adamgen/monom/tests/harness`), with its own `go.mod`/`go.sum` for its test-only dependencies: `gopkg.in/yaml.v3`, `github.com/creack/pty` and `github.com/hinshun/vt10x`. The root `go.mod` has no dependencies. It doesn't import the root module either; it only builds and runs `bin/mnmd` and `src/monom`.
- `tests/harness/testcases.go` loads and validates the YAML with `gopkg.in/yaml.v3`. If any selected file is invalid, `TestCases` fails before running a single case.
- `tests/harness/cases_test.go` is the runner. Unless `MONOM_TREE` is set, it first builds `bin/mnmd` with `./build.sh` and `VERSION=v0.0.0-cases`, because `src/monom` calls it; `mnmd.yaml` expects that version. The build overwrites the checkout's `bin/mnmd`. Then it runs each case with `os/exec` in `bash --norc --noprofile -c` or `zsh --no-rcs -c`. It strips `_MONOM_PROJECT_ROOT`, `_MONOM_USER_CONFIG`, `MONOM_DEBUG_LOG`, `MONOM_ACTIVE` and `MONOM_CHECK_ROOT_CONTENTS` from the environment, and each shell run times out after 30 seconds.
- The Tab press is performed by two embedded shell snippets: `tests/harness/testdata/tab.bash`, which shellcheck lints, and `testdata/tab.zsh`. The runner assigns the typed line to `_case_line` before either one runs.
- `keys` cases use the session helper in `tests/harness/pty_test.go` (see above).
- Go never crosses a module boundary with `./...`, so `go build`, `go vet` and `go test ./...` at the root don't touch the harness. `make test-cases` runs `go test -count=1 ./...` inside `tests/harness`: the loader's unit tests, `TestCases` and `TestInstallScript`, once each. `-count=1` matters because the shells, `src/monom` and `bin/mnmd` are invisible to Go's test cache; if you run `go test` in the harness yourself, pass it too.
- The Makefile exports `GOWORK=off`. No `go.work` is committed: gopls handles a nested module without one, and a workspace would merge the two modules' dependency resolution. `go.work` is gitignored for local use.
- None of this reaches `mnmd`: building monom needs no module downloads at all.

### Real key presses (action: keys)

A keys case starts a real interactive shell in a 100×24 pseudo-terminal (`github.com/creack/pty`), types `input`, presses Tab `tabs` times, and reads back two things:

- **`line`**: the edit buffer, dumped by a key bound to Ctrl-] (a `bind -x` function in bash, a zle widget in zsh) that doesn't change it.
- **the screen**: rendered by a terminal emulator (`github.com/hinshun/vt10x`), so cursor movement and redraws don't matter. `candidates` are the words in the rows below the prompt line, up to the next prompt; bash redraws the prompt under its listing, zsh keeps the cursor on the line. Column layout is ignored.

The session is set up like a user's shell, with everything that could vary pinned:

- A temporary `HOME` and `TERM=xterm`, `LANG=C.UTF-8`, plus `PATH` (with the repo's `bin/` first) and the case's `env`; nothing else from your environment.
- bash: `bash --noprofile --rcfile <tmp>/.bashrc -i` and a private inputrc: no bracketed paste or bell, `show-all-if-ambiguous off` (so the first Tab completes the common prefix and the second lists), no pager or colours.
- zsh: `zsh --no-globalrcs -i` with `ZDOTDIR=<tmp>`: `emulate -R zsh`, `auto_menu auto_list list_ambiguous no_menu_complete`, and bracketed paste off. On an ambiguous word the first Tab lists and the second inserts the first candidate. `compinit -C` loads a compdump that is built once per run.
- The rc then `cd`s into `root` and sources `src/monom`, and the prompt is `PROMPT$ `.

Nothing waits a fixed time. The shells write invisible terminal title sequences as markers: one before every prompt, one inside the prompt so it appears only once the line editor is ready for keys, and one with the line dump. Each wait gives up after 5 seconds and prints the screen and the raw terminal output.

Behavior differs between the shells here, so put shell-specific expectations in a group with `shells: [bash]` or `shells: [zsh]`, as `monom_keys.yaml` does.

### What is compared

- **enter:** with `expect`, stdout and stderr interleaved, which is what a terminal shows; with `stdout`/`stderr`, each stream apart. Plus the exit status. Interleaving depends on when each stream is flushed, so a case whose output mixes both streams should use `stdout`/`stderr`.
- **keys:** `line`, exactly, and `candidates` when given, as a set.
- **tab:** the candidates the completion function offers, one per line. Both sides are sorted before comparing, because display order belongs to the shell. A tab case also fails if completion writes anything to stderr or exits non-zero, since completion must never be noisy mid-typing.
  - In bash, the candidates are `COMPREPLY` after calling the function that `complete -p <word>` names, with `COMP_WORDS`, `COMP_CWORD`, and `COMP_LINE` set the way readline sets them.
  - In zsh, `compinit` runs before sourcing, so `compdef` registers the real function in `$_comps`. `compadd` is replaced by a function that prints the candidates matching the word under the cursor, which is the prefix match real `compadd` applies.

**Matching:**

- **`exact`** compares line by line, character for character. Trailing newlines at the very end of the output are ignored. Nothing else is.
- **`normalized`** trims each line, collapses runs of whitespace to one space, and drops blank lines on both sides first. Use it only when spacing is genuinely not part of the behavior.

### Failures

A failing case prints everything needed to reproduce it, and a unified diff:

```
--- FAIL: TestCases/monom_run/a_group_lists_its_children_instead_of_running_anything/zsh (0.03s)
    cases_test.go:172:
          case:   a group lists its children instead of running anything  (tests/cases/monom_run.yaml:24)
          shell:  zsh    root: fixtures/demo-project
          input:  "monom infra"
          action: enter    match: exact
          result: output differs; exit code 1, expected 0
            --- expected
            +++ actual
            @@ -1 +1,2 @@
            -monom: 'infra' is a group
            +monom: 'infra' is a command group
            +available: cloud, local
```

When the difference is whitespace only, the diff shows spaces as `·` and tabs as `→`.


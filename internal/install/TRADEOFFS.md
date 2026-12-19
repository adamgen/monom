# Tradeoffs — `mnmd install` and the activation nudge

Decisions here were contested. The code shows *what* install does; this file records *why* the losing option lost.

---

## The nudge is unconditional, and it goes to stderr

**Chosen:** every subcommand except `install` prints `hint: run 'mnmd install' to activate shell integration` to stderr when `MONOM_ACTIVE` is unset.

**Rejected:** printing it only for interactive terminals (`isatty`), or once per day via a state file.

**Why.** The failure this catches is a user who built the binary, ran `mnmd filter`, saw plausible output, and concluded monom is installed — when in fact no shell is sourcing `src/monom` and Tab does nothing. The hint has to fire in exactly the situation where the user is poking at the binary directly, which is the situation a tty check would also flag, but a tty check adds a way to be wrong (piped-but-interactive sessions) for no gain. A state file adds a file.

Stderr is what makes the unconditional version tolerable: `mnmd pack a b` still emits nothing but the resolved path on stdout, so `$(mnmd pack ...)` in the shell binding is unaffected. The nudge is visible to a human and invisible to a pipe.

**What it costs.** Scripts that capture combined output (`2>&1`) from `mnmd` without setting `MONOM_ACTIVE` will see the hint interleaved. Accepted — `MONOM_ACTIVE=1` is a one-word opt-out for anyone who means it.

---

## `src/monom` is located from the binary, not from `$PATH` or a build-time constant

**Chosen:** `os.Executable()` → `filepath.EvalSymlinks` → `../src/monom`.

**Rejected:** baking the install prefix in at build time with `-ldflags`, or searching `$PATH` for a sibling `src/`.

**Why.** The symlink resolution is the whole point. A user who installs via `install.sh` (which links `~/.local/bin/mnmd`), or via `ln -s ~/dev/monom/bin/mnmd ~/bin/mnmd`, gets an `os.Executable()` that points at the symlink; joining `../src/monom` to *that* yields a path in `~/` that does not exist. Resolving to the real binary first makes the layout assumption — binary at `<root>/bin/mnmd`, sources at `<root>/src/` — hold under every installation method that preserves the tree.

A build-time constant would be more robust still, but it requires the build to know its final install location, which is false for `make build` followed by `mnmd install` — the primary path today.

**What it costs.** The `<root>/bin` + `<root>/src` layout is now load-bearing and cannot change without changing this function. Relocating either directory breaks install silently for anyone using a symlink.

---

## A Homebrew keg path is mapped to its opt path at run time

**Chosen:** after resolving symlinks, a path of the form `<prefix>/Cellar/<formula>/<version>/<rest>` becomes `<prefix>/opt/<formula>/<rest>`, but only when `<prefix>/opt/<formula>` exists and resolves to that same keg. So `mnmd install` from Homebrew writes `source "/opt/homebrew/opt/monom/libexec/src/monom"`.

**Rejected:** (a) stamping the opt path into the binary at build time (`-ldflags -X`), passed by the formula; (b) leaving `mnmd install` alone and telling Homebrew users to copy a `source` line from the formula's caveats instead.

**Why.** Homebrew links `bin/mnmd` straight into the versioned keg, so plain symlink resolution yields `Cellar/monom/0.1.0/...`. `brew upgrade` followed by `brew cleanup` deletes that directory, and every new shell then fails to source the rc line. (a) needs a Homebrew-specific build, but the formula installs the same release tarballs `install.sh` does (see the next entry). (b) leaves a trap in place: the stderr nudge tells every user to run `mnmd install`, and a Homebrew user who follows it gets the broken line. The opt check keeps the mapping from ever producing a path that doesn't exist: an unlinked or old keg keeps its own path.

**What it costs.** `install` knows Homebrew's directory layout (`Cellar`, `opt`). If Homebrew changes it, the mapping silently stops applying and installs fall back to the keg path, which breaks after the next upgrade and cleanup.

---

## The Homebrew formula installs the release tarballs; it doesn't build from source

**Chosen:** `./build.sh formula` writes a formula whose `url` is the `monom-<os>-<arch>.tar.gz` release asset for the user's platform, checked against the sha256 from `checksums.txt`. It installs the tarball's `bin/` + `src/` into `libexec` and links `bin/mnmd`. The release workflow pushes it to the `adamgen/homebrew-monom` repository.

**Rejected:** a source formula (`depends_on "go" => :build`, then `./build.sh`), with or without bottles built in CI.

**Why.** A tap without bottles builds on every user's machine, so the first `brew install` pulls in a Go toolchain of several hundred MB to compile a dependency-free binary that the release already ships. Bottles fix that, but they need a second CI pipeline (`brew test-bot`, bottle uploads, a `pr-pull` step). The tarballs are already built, checksummed, and tested by the release workflow, and they are the same files `install.sh` installs, so both install routes run identical binaries.

**What it costs.** homebrew-core only accepts formulae that build from source, so moving there means writing a source formula. Platforms without a tarball (anything but linux and darwin × amd64 and arm64) can't `brew install` monom.

---

## install.sh downloads a release tarball; it doesn't clone and build

**Chosen:** `install.sh` fetches a prebuilt `monom-<os>-<arch>.tar.gz` from the GitHub release, verifies its SHA-256, and unpacks the `bin/` + `src/` tree into `~/.local/share/monom`. When the release has no tarball for the platform it stops with an error; building from a checkout with `./build.sh` is documented instead of automated.

**Rejected:** cloning the repo and running `make build`, which was the documented install before.

**Why.** A clone-and-build install requires git, make and a Go toolchain on every machine that wants tab completion, and it failed halfway for anyone without Go: the clone was left behind, no binary, no rc line. The release tarball needs only curl and tar, and the checksum makes a truncated or tampered download fail loudly instead of installing. Asset names carry no version, so `releases/latest/download/<name>` works without an API call or `jq`.

**What it costs.** The one-liner only installs a prebuilt binary once a release exists, so releases now have to be cut (push a `v*` tag). An install tree is not a checkout: it has no fixtures or tests, and updating means re-running the installer rather than `git pull`. Platforms without a tarball need Go and a manual checkout build, which keeps the script short enough to read before piping it to bash.

---

## install.sh delegates the rc line to `mnmd install`

**Chosen:** after placing the tree, `install.sh` runs `<dir>/bin/mnmd install`. It does no rc handling of its own; if `mnmd install` fails it prints the `source` line to add by hand.

**Rejected:** reimplementing shell detection and rc editing in the shell script.

**Why.** Two implementations of "which rc file, and is the line there" would drift. The Go one is covered by the e2e cases and is what users of a checkout run anyway.

**What it costs.** The installer depends on the binary it just downloaded running on the machine, which it checks first (`mnmd version`) before replacing an existing install. An rc line written by hand under another spelling (`~`, `$HOME`) isn't recognised by `mnmd install`, so it adds its own line next to it.

---

## Idempotency is a substring match, not a marker comment

**Chosen:** `alreadyInstalled` scans the rc file for any non-comment line containing the resolved `src/monom` path.

**Rejected:** writing a `# >>> monom >>>` … `# <<< monom <<<` block and detecting that, the way conda and rbenv do.

**Why.** A managed block is the right answer when the tool needs to *rewrite* or *remove* its own lines later. install only ever appends one line and never modifies it, so the block buys nothing and costs a parser plus a failure mode when a user edits inside the markers. Skipping commented lines means a user can disable the integration by commenting it out and a re-run will restore it — the behavior a comment implies.

**What it costs.** Two monom checkouts installed from different paths both append their own line, and both will be sourced. That is arguably correct (they are different installs), but it is not deduplicated and nothing warns about it.

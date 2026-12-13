# monom Constitution

> A constitution defines the invariants of a project — the principles that remain true as everything else changes, and that resolve conflicts before they are argued. It is normative, not descriptive: it says what should be, not what currently is. It does not contain implementation state, migration plans, or unsettled assumptions.
>
> This document governs the monom project. All architectural decisions and AI-assisted work must be validated against it. When in doubt, re-read this document.

---

## Spelling & Casing

The project name is **monom** — always lowercase, even at the start of a sentence. Never "Monom".

---

## Mission

monom is a CLI framework that turns a file tree into a tab-completable command tree. You organize your scripts in folders, optionally add a `monom` config file that customizes how commands are discovered and run, and monom automatically gives you a full-featured CLI with tab completion — in any shell, for any script language.

The core promise: **your file tree is your command tree**. Folders become command categories. Scripts become commands. No boilerplate, no registration, no framework lock-in.

---

## Audience

There are two distinct roles:

**The CLI Author** — a developer building a CLI tool or monorepo manager using monom. They write the command scripts and, when they need to customize anything, the `monom` config file. They work against the monom interface.

**The CLI User** — a developer (often on the same team) who uses the CLI the author built. They type `my-tool <Tab>` and run commands. They never know or care that monom exists underneath.

monom must serve both: give authors a clean, minimal interface to implement; give users a seamless, fast, native-feeling CLI experience.

---

## Goals

1. Make it trivial to build a CLI tool or monorepo manager in any scripting language.
2. Provide free, correct tab completion for bash and zsh (with more shells supported in the future).
3. Support both standalone CLI tools (like `git`) and internal monorepo managers (like `acme ui build`).
4. Remain language-agnostic — commands can be shell, Python, Node, Ruby, anything with a shebang.
5. Follow [clig.dev](https://clig.dev/) guidelines for CLI behavior (see Key Reference Files for when to consult it).
6. Be fast. Completion must feel instant. No perceptible latency from monom's own overhead.
7. Be testable. Every piece of logic has a clear home and a clear testing strategy.

---

## Principle: Go Owns Logic, Shell Owns Surface

This is the primary architectural principle.

**Go handles** all internal decision-making: project root discovery, calling the user's config file, completion filtering, command resolution, argument parsing, and all data transformation.

**Shell handles** only what is technically impossible to do in Go: sourcing into the parent shell session, registering completion hooks, and exec-ing the resolved command file.

**The test:** Before writing any shell code, ask — "is there a technical reason this cannot be in Go?" If the answer is no, it goes in Go.

---

## Principle: Minimize Subprocess Roundtrips

A chain of subprocesses passing data through pipes is hard to reason about, hard to debug, and hard to test in isolation. Each boundary should exist only because there is no alternative.

---

## Principle: Errors Carry Their Own Exit Code

A subcommand's outcome is determined by the typed error it returns, not by its call site in `main.go`. Every error carries its own exit code via the `CodedError` interface, and all exit codes are defined in a single central registry (`internal/cli/cli.go`). The dispatcher resolves exit codes uniformly — no per-subcommand branching.

---

## Principle: Pluggability via Hooks

monom defines a small set of default behaviors (command discovery, path resolution, etc.). For each, the CLI author MAY expose a hook in their user config to intercept, transform, or extend the default. Hooks are discovered by convention: they are subcommands of the monom config file. If a hook is absent, monom uses its default behavior.

**Hooks are freely optional with zero ceremony.** An author adds a hook by implementing its subcommand and omits it by not implementing it — no registration, no opt-out marker, no signal to *decline* a hook. Calling an absent hook MUST fall back to the default without error, inferred from the hook's natural "did nothing" behavior. monom MUST NOT require a sentinel exit code or any other protocol an author must satisfy to indicate a hook is unimplemented.

The pluggability principle guides design: when monom adds a new default behavior, the question is always "should this be hookable?" Authors get a minimal required surface to implement and a clearly-defined seam for everything they want to customize.

The current hooks are documented in `architecture.md`.

---

## Principle: The Required User Config Interface Requires a Constitution Amendment to Change

The monom config file (the file named `monom` at the project root) is the seam between monom and the author's project. The set of subcommands monom *requires* it to expose is part of monom's stability contract — projects that comply today must continue to work tomorrow.

The currently required interface is **empty**: the config file itself is optional, and every subcommand of a hook-script config is an optional hook.

> **Amendment (zero-config discovery).** `complete` was previously the one required subcommand. It is now an optional hook: when it prints nothing — including when there is no config file, or the config is not a hook script — monom falls back to its built-in default discovery (`mnmd discover`). Projects that implement `complete` keep working unchanged, because a hook that prints something still replaces the default entirely. The reason: requiring authors to write discovery logic before anything works contradicts "no boilerplate, no registration".

Adding to this required set, removing from it, or changing the contract of any required subcommand requires an amendment to this document. Optional hooks are documented in `architecture.md` and may evolve there without amendment.

monom does not care how the required interface is implemented — shell, Python, Go, anything that prints to stdout.

---

## Principle: Testing Is Layered

Logic and surface are tested with different tools and must not be conflated:

- **e2e tests** cover the full CLI surface — a line typed into a real shell, then what the user sees: stdout, stderr, exit codes, Tab candidates, the edited line. These are the contract: they define what monom promises its users. They are declarative cases, written without reference to the implementation language, so any implementation of monom can be held to the same suite.
- **Completion e2e tests** execute in a shell environment as close as possible to where tab completion functions and bindings actually run.
- **Go unit tests** cover only what the binary cannot show: internal edge cases no CLI input reaches.

If a behavior is observable from the CLI, it is an e2e case and not a unit test; a unit test of the same scenario is a second copy that drifts.

---

## Principle: Documentation Is Load-Bearing or Absent

Prose that restates what the code already says is not free — it is a second copy that drifts, and a reader who trusts it is worse off than one who read the source. monom therefore writes documentation in exactly three places, each holding something the code cannot hold on its own.

**The code describes itself.** Behavior, structure, and contract are read from the source and the tests. Nothing may exist only as a written description of what a function does. If the code is hard to read, the fix is the code.

**Canonical documents hold high-level decisions.** `constitution.md` (invariants), `architecture.md` (the intended shape and the interfaces between parts), and `terminology.md` (names). These answer questions no single file can answer, because they are about the relationships between files. A decision belongs here when someone reading any one package would be unable to infer it.

**Co-located documents hold critical tradeoffs.** When a decision was genuinely contested — a real alternative was considered and rejected for a reason that is not obvious from the outcome — that reasoning lives in a `TRADEOFFS.md` next to the code implementing it. It records what was chosen, what was rejected, why, and what the choice costs. Its purpose is to stop a future contributor from "fixing" a deliberate decision, and to let them overturn it honestly if the reasoning has expired.

**Everything else is not written down.** There are no standing specification documents, no change proposals, and no task files. Work is described when it is proposed, done, and then read from the code. Intended-but-unstarted work is a line in `BACKLOG.md`, not a document.

**The test:** before writing prose, ask — "could a competent reader derive this from the code?" If yes, do not write it. If no, ask whether it is a high-level decision (canonical document) or a contested tradeoff (co-located `TRADEOFFS.md`). If it is neither, it probably does not need to be written at all.

---

## Principle: Static and Lint Checks Must Pass

- All shell files must pass `shellcheck` with no suppressions except those documented inline with an explanation.
- All Go code must pass `go vet` with no errors.

---

## Key Reference Files

- `terminology.md` — canonical definitions of all domain terms. Read before naming anything.
- `architecture.md` — current intended architecture: the binary, shell files, data flow.
- `CLAUDE.md` — AI working guide (how to work in this repo).
- `**/TRADEOFFS.md` — contested decisions, next to the code that implements them. Read the one beside a file before changing that file's behavior.
- `BACKLOG.md` — intended future work. Statements of intent, not commitments.
- [clig.dev](https://clig.dev/) — CLI design guidelines. Consult when designing or reviewing any user-facing behavior: argument conventions, output format, error messages, help text, exit codes, environment variables, or interactive behavior. Not required reading for every edit — use it as a review standard when the CLI surface is changing.

.PHONY: help build dist test test-cases test-cases-rust fmt-check vet lint clean check site-build site-dev

# The case runner is a separate Go module (tests/harness). Workspaces are off
# so a local go.work can't change how either module resolves dependencies.
export GOWORK := off
HARNESS := tests/harness

help: ## Show available targets
	@awk -F'##' '/^[a-zA-Z_-]+[^#]*:.*##/ { split($$1, a, ":"); printf "  %-12s %s\n", a[1], $$2 }' $(MAKEFILE_LIST)

# build.sh owns the flags and version stamping; install.sh uses it too, so a
# source install never needs make.
build: ## Compile bin/mnmd (via build.sh)
	./build.sh

dist: ## Cross-compile the release tarballs and checksums.txt into dist/ (via build.sh)
	./build.sh dist dist

test: ## Run Go unit tests (root module; the tests/harness module is separate)
	go test ./...

# Runs the harness module's tests: the YAML loader's unit tests, TestCases
# (the e2e suite) and TestInstallScript.
# -count=1: the cases run shells and bin/mnmd, which Go's test cache can't see.
# One file: CASES=tests/cases/monom_run.yaml make test-cases
test-cases: build ## Run the e2e suite: the declarative cases (tests/cases/*.yaml) in bash and zsh
	cd $(HARNESS) && go test -count=1 ./...

# The Rust port (rust/) held to the same cases: a release-shaped tree in
# tmp/rust-tree, passed to the runner as MONOM_TREE. Needs cargo.
RUST_TREE = $(CURDIR)/tmp/rust-tree
test-cases-rust: ## Run the e2e cases against the Rust port of mnmd (needs cargo)
	cd rust && MONOM_VERSION=v0.0.0-cases cargo build --quiet --release
	mkdir -p $(RUST_TREE)/bin
	cp rust/target/release/mnmd $(RUST_TREE)/bin/mnmd
	cp -R src $(RUST_TREE)/
	cd $(HARNESS) && MONOM_TREE=$(RUST_TREE) go test -count=1 -run TestCases ./...

GO_DIRS = cmd internal $(HARNESS)

fmt-check: ## Fail if any Go file in either module needs gofmt
	@out=$$(gofmt -l $(GO_DIRS)); if [ -n "$$out" ]; then echo "gofmt -w needed:"; echo "$$out"; exit 1; fi

vet: ## Run go vet on both modules
	go vet ./...
	cd $(HARNESS) && go vet ./...

SHELL_FILES = build.sh install.sh rust/compare.sh src/monom src/monom.bash $(HARNESS)/testdata/tab.bash

lint: ## Run shellcheck on all shell files (zsh excluded: SC1071)
	shellcheck $(SHELL_FILES)

clean: ## Remove build artifacts
	rm -rf bin/mnmd dist

check: build fmt-check vet ## Build, gofmt, vet, Go unit tests, the e2e cases, and lint
	go test ./...
	@$(MAKE) test-cases
	shellcheck $(SHELL_FILES)

# The marketing site (site/) is not part of the runtime and not in `check`.
site-dev: ## Run the marketing site locally (needs Node 20+)
	cd site && npm install && npm run dev

site-build: ## Typecheck, build, and prerender the marketing site
	cd site && npm ci && npm run typecheck && npm run build && node scripts/prerender.mjs

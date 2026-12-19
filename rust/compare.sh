#!/usr/bin/env bash
# Builds mnmd from Go (./build.sh) and from Rust (cargo, static musl when the
# target is installed) and prints their sizes and the mean wall time of the
# calls the shell makes on each Tab press and Enter.
#
#   rust/compare.sh [RUNS]      (default 500 runs per command)
#
# The behavior comparison is the e2e suite: MONOM_TREE=<tree> make test-cases.
set -euo pipefail
if [ -z "${EPOCHREALTIME:-}" ]; then
  echo "compare.sh: needs bash 5 or later for \$EPOCHREALTIME (on macOS: brew install bash)" >&2
  exit 1
fi
cd "$(dirname "$0")/.."
runs="${1:-500}"
out="tmp/compare"
mkdir -p "$out/go/bin" "$out/rust/bin" "$out/big"

OUT="$out/go/bin/mnmd" VERSION=v0.0.0-cases ./build.sh >/dev/null
target=""
if rustup target list --installed 2>/dev/null | grep -qx "$(uname -m)-unknown-linux-musl"; then
  target="$(uname -m)-unknown-linux-musl"
fi
(cd rust && MONOM_VERSION=v0.0.0-cases cargo build --quiet --release ${target:+--target "$target"})
cp "rust/target/${target:+$target/}release/mnmd" "$out/rust/bin/mnmd"
cp -R src "$out/go/" && cp -R src "$out/rust/"

# A larger project for discovery: 40 directories of 25 scripts.
if [ ! -e "$out/big/monom" ]; then
  : > "$out/big/monom"
  for d in $(seq 1 40); do
    mkdir -p "$out/big/group$d"
    for f in $(seq 1 25); do
      printf '#!/bin/sh\n' > "$out/big/group$d/cmd$f.sh"
      chmod +x "$out/big/group$d/cmd$f.sh"
    done
  done
fi

# mean <runs> <cmd...>: the mean wall time of one call, in milliseconds.
mean() {
  local n="$1" i start end; shift
  start=$EPOCHREALTIME
  for ((i = 0; i < n; i++)); do "$@" >/dev/null 2>&1 || true; done
  end=$EPOCHREALTIME
  awk -v s="$start" -v e="$end" -v n="$n" 'BEGIN { printf "%8.3f", (e - s) * 1000 / n }'
}
filter() { printf 'db/migrate\ndb/seed\ninfra/cloud/deploy\nrelease\n' | "$1" filter infra c; }

export MONOM_ACTIVE=1
printf '%-34s %10s %10s\n' "" go rust
printf '%-34s %10s %10s\n' "binary (bytes)" "$(wc -c < "$out/go/bin/mnmd")" "$(wc -c < "$out/rust/bin/mnmd")"
printf '%-34s %10s %10s\n' "gzip -9 (bytes)" "$(gzip -9c "$out/go/bin/mnmd" | wc -c)" "$(gzip -9c "$out/rust/bin/mnmd" | wc -c)"

demo="$PWD/fixtures/demo-project" big="$PWD/$out/big"
time_row() {
  local label="$1" d="$2"; shift 2
  printf '%-34s' "$label (ms)"
  for impl in go rust; do
    local bin="$PWD/$out/$impl/bin/mnmd"
    printf ' %10s' "$(cd "$d" && mean "$runs" "${@/\{bin\}/$bin}")"
  done
  echo
}
time_row "version" "$demo" "{bin}" version
time_row "pack db migrate" "$demo" "{bin}" pack db migrate
time_row "discover (demo, 7 commands)" "$demo" "{bin}" discover
time_row "discover (1000 scripts)" "$big" "{bin}" discover
time_row "check (1000 scripts)" "$big" "{bin}" check
time_row "filter (stdin)" "$demo" filter "{bin}"

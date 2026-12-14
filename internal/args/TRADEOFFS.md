# Tradeoffs — `mnmd args`

Decisions here were contested. The code shows *what* `mnmd args` does; this file records *why* the losing option lost.

---

## An absent value flag prints nothing and exits 0

**Chosen:** `mnmd args env -- "$@"` with no `--env` among the arguments prints nothing and exits 0.

**Rejected:** exit 1 when the flag is absent, so a script could tell "absent" from `--env=""`.

**Why.** The helper's shape is `X=$(mnmd args x -- "$@")` inside a command script, and most scripts run with `set -e`. A non-zero exit for the ordinary case — an optional flag not given — would abort those scripts at the assignment, so every call would need `|| true`. With exit 0, a default is `${X:-default}`, and exit 1 is left for what is actually wrong (a value flag given without its value).

**What it costs.** `--env=` (explicitly empty) and no `--env` at all look the same to the script. A script that must tell them apart has to scan `"$@"` itself.

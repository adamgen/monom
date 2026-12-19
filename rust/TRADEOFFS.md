# rust/ — Tradeoffs

## Go's library behavior is re-implemented, not approximated with Rust crates

**Chosen:** the port has no dependencies. `util.rs` re-implements the Go behavior that reaches a user: `path.Clean`, `filepath.Join`, `%q` quoting, `path.Match` (including its check that the whole pattern is well formed), and `bufio.ScanLines`. `mapfile.rs` has a JSON tokenizer with the states of Go's `json.Decoder.Token`, and a validator that finds the first bad byte where Go's `json.Unmarshal` does, for the line and column.

**Rejected:** `serde_json` for the map file, and `glob` or `globset` for `discover.hide`.

**Why.** The e2e cases pin the messages, and the messages come from these functions. `serde_json` words its errors its own way, as in ``expected `:` at line 3 column 7``, not as monom's `invalid JSON at line L, column C` or `invalid JSON: the file ends early`. Matching Go would mean a custom visitor that tracks Go's token states anyway: which of a duplicate key, a bad value and a syntax error is reported first depends on how far Go's decoder has read. The glob crates are not `path.Match`: they differ on which patterns are malformed and on character classes, and the error `invalid pattern: a [ without its ], or a \ at the end` depends on that. A dependency also adds build time and size, and the point of the port is a smaller binary.

**What it costs.** About 400 lines that copy Go's standard library and must keep agreeing with it. The cases cover the messages. Inputs no case reaches, such as an odd glob class or a malformed JSON escape, were checked once by a differential run against the Go binary, which is not kept in the repo. A later Go release that changes one of these functions would make the two builds diverge, and nothing fails until a case covers the difference.

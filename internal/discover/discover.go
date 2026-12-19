// Package discover implements monom's default discovery: turning the project
// root's file tree into the set of registered command paths without any help
// from the CLI author.
//
// Discovery runs in two stages. The scan is broad: every executable regular
// file under the root, minus noise (see skipDir). The gate is narrow: a
// scanned executable is registered only if it has a shebang or its name
// matches NamePattern. The project's monom config can extend the noise with
// discover.hide patterns. Explicitly declared paths (from a declarative monom
// config file) are registered regardless of the scan, the noise rules, and the
// gate — including hide patterns.
//
// Unless the config turns it off, every registered script's command name
// drops its suffix (see Stem and stripSuffixes).
package discover

import (
	"io/fs"
	"os"
	"path"
	"path/filepath"
	"regexp"
	"sort"
	"strconv"
	"strings"

	"github.com/adamgen/monom/internal/config"
	"github.com/adamgen/monom/internal/root"
)

// NamePattern is the naming gate for executables without a shebang (typically
// compiled binaries): an extensionless, lowercase command name that is also a
// clean completion token, like the demo project's `release` or `db/migrate`.
var NamePattern = regexp.MustCompile(`^[a-z0-9][a-z0-9_-]*$`)

// noiseDirs are directory names whose contents are never scanned: dependency
// trees and build output that routinely contain executables nobody means as
// commands.
var noiseDirs = map[string]bool{
	"node_modules": true,
	"vendor":       true,
	"__pycache__":  true,
	"venv":         true,
	"target":       true,
	"dist":         true,
}

// Via names the gate rule that registered a command.
type Via string

const (
	ViaShebang  Via = "shebang"
	ViaPattern  Via = "name pattern"
	ViaDeclared Via = "declared"
)

// Command is a registered command path.
type Command struct {
	Path string // slash-delimited, relative to the project root; a script's suffix stripped
	Via  Via
}

// Skipped is a scanned executable that did not pass the gate.
type Skipped struct {
	Path   string
	Reason string
}

// Result is the outcome of Discover.
type Result struct {
	Commands   []Command // registered: gated scan results plus declarations
	Skipped    []Skipped // executables the scan found but the gate rejected
	Unreadable []string  // directories the scan could not read
	Invalid    []string  // declarations that do not name an executable file
	Conflicts  []string  // scripts suffix stripping could not give their command name
}

// Paths returns the registered command paths.
func (r Result) Paths() []string {
	out := make([]string, len(r.Commands))
	for i, c := range r.Commands {
		out[i] = c.Path
	}
	return out
}

// Discover scans projectRoot and returns the registered command set, sorted by
// path. declared are command paths the author registered explicitly; they
// bypass both the noise rules and the gate, but must name an executable file.
// settings.Hide are the config's discover.hide patterns (see
// isHiddenOrPrivate); an invalid pattern matches nothing. Scripts' command
// paths have their suffix stripped unless settings turn it off; Skipped,
// Invalid and Conflicts name files as they are on disk.
func Discover(projectRoot string, declared []string, settings config.Settings) Result {
	var res Result
	hide := settings.Hide
	seen := map[string]bool{}

	for _, d := range declared {
		if seen[d] {
			continue
		}
		if problem := validateDeclared(projectRoot, d); problem != "" {
			res.Invalid = append(res.Invalid, problem)
			continue
		}
		seen[d] = true
		res.Commands = append(res.Commands, Command{Path: d, Via: ViaDeclared})
	}

	_ = filepath.WalkDir(projectRoot, func(p string, d fs.DirEntry, err error) error {
		rel, _ := filepath.Rel(projectRoot, p)
		rel = filepath.ToSlash(rel)
		if err != nil {
			if d != nil && d.IsDir() {
				res.Unreadable = append(res.Unreadable, rel)
				return fs.SkipDir
			}
			return nil
		}
		if p == projectRoot {
			return nil
		}
		name := d.Name()
		if d.IsDir() {
			if skipDir(p, rel, name, hide) {
				return fs.SkipDir
			}
			return nil
		}
		if isHiddenOrPrivate(rel, name, hide) || rel == root.ConfigFileName || seen[rel] {
			return nil
		}
		if !isExecutableFile(p) {
			return nil
		}

		switch {
		case strings.ContainsRune(rel, ' '):
			res.Skipped = append(res.Skipped, Skipped{Path: rel, Reason: "its path has a space, so it cannot be typed as a command; rename it"})
		case config.HasShebang(p):
			res.Commands = append(res.Commands, Command{Path: rel, Via: ViaShebang})
		case NamePattern.MatchString(name):
			res.Commands = append(res.Commands, Command{Path: rel, Via: ViaPattern})
		default:
			res.Skipped = append(res.Skipped, Skipped{Path: rel, Reason: "it has no #! line, and its name is not a-z, 0-9, - and _ starting with a-z or 0-9; add a #! line, rename it, or declare it in the monom config file"})
		}
		return nil
	})

	if settings.StripsSuffix() {
		res.Commands, res.Conflicts = stripSuffixes(projectRoot, res.Commands)
		sort.Strings(res.Conflicts)
	}
	sort.Slice(res.Commands, func(i, j int) bool { return res.Commands[i].Path < res.Commands[j].Path })
	return res
}

// skipDir reports whether a directory's contents are excluded from the scan:
// hidden and underscore-prefixed (private) directories, directories the
// config hides, noise directories, and nested monom projects, which own their
// own command tree.
func skipDir(p, rel, name string, hide []string) bool {
	return isHiddenOrPrivate(rel, name, hide) || noiseDirs[name] || root.HasConfigFile(p)
}

// isHiddenOrPrivate matches dot-prefixed names, the underscore prefix monom
// uses for internals (e.g. `_monom_cfg`), which authors can use for helper
// scripts that must not become commands, and the project's own discover.hide
// patterns. rel is the entry's slash-delimited path relative to the project
// root and name its last segment. A pattern without a slash is matched
// against name, so it hides matching entries at any depth; a pattern with a
// slash is matched against the whole of rel. Both use path.Match, whose `*`
// never crosses a slash.
func isHiddenOrPrivate(rel, name string, hide []string) bool {
	if strings.HasPrefix(name, ".") || strings.HasPrefix(name, "_") {
		return true
	}
	for _, pattern := range hide {
		subject := name
		if strings.ContainsRune(pattern, '/') {
			subject = rel
		}
		if ok, _ := path.Match(pattern, subject); ok {
			return true
		}
	}
	return false
}

// isExecutableFile reports whether p (following symlinks) is a regular file
// with any execute bit set.
func isExecutableFile(p string) bool {
	fi, err := os.Stat(p)
	return err == nil && fi.Mode().IsRegular() && fi.Mode()&0o111 != 0
}

// validateDeclared returns a problem description for a declaration that does
// not name an executable regular file inside the root, or "".
func validateDeclared(projectRoot, rel string) string {
	if strings.ContainsRune(rel, ' ') {
		return "declared command " + strconv.Quote(rel) + " has a space in its path, so it cannot be typed as a command; rename it"
	}
	p := filepath.Join(projectRoot, filepath.FromSlash(rel))
	fi, err := os.Stat(p)
	switch {
	case err != nil:
		return "declared command " + strconv.Quote(rel) + " does not exist (declarations are paths from the project root)"
	case fi.IsDir():
		return "declared command " + strconv.Quote(rel) + " is a directory; declare the commands inside it"
	case fi.Mode()&0o111 == 0:
		return "declared command " + strconv.Quote(rel) + " is not executable (chmod +x " + rel + ")"
	}
	return ""
}

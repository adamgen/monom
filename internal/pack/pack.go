package pack

import (
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"github.com/adamgen/monom/internal/cli"
	"github.com/adamgen/monom/internal/discover"
	"github.com/adamgen/monom/internal/root"
)

// GroupError is returned by Pack when the user's tokens resolve to a directory
// (a command group) rather than an executable file. A directory is not a
// failure: it is a noun in monom's noun→verb file tree, but it is not itself a
// runnable command.
//
// GroupError carries only the resolved path — deliberately not a child listing.
// Discovery is the job of the `complete` hook (see terminology.md), so the set
// of commands under a group is sourced from `complete | mnmd filter`, never from
// pack reading the filesystem. Keeping pack a pure resolver means it returns an
// error xor a value, and the command tree has a single source of truth.
type GroupError struct {
	Path string // absolute path of the resolved group directory
}

func (e *GroupError) Error() string { return "resolved path is a command group: " + e.Path }
func (e *GroupError) ExitCode() int { return cli.ExitCodes.GroupError }

// Pack resolves the leading words of a command line to an absolute
// executable path within the monom project, and returns how many words it
// used: the words after them are the command's arguments.
//
// words are the space-separated CLI arguments the user typed (e.g.
// ["category", "sub_command", "--force"]). Pack walks them from the project
// root discovered by FindProjectRoot: a word naming a directory descends into
// it, and the first word naming a file is the command. When nothing exists at
// a word, it may be a command name whose file suffix default discovery
// stripped: the one script (an executable with a shebang) in that directory
// with that stem (setup → setup.sh) is the command instead. Pack does this
// whether or not stripping is on, without reading the config.
//
// Returns an error if words is empty, no project root is found, a word names
// nothing, a stem names more than one script, or the command is not
// executable. When every word names a directory, it returns a *GroupError — a
// distinct outcome signalling "this is a command group", not a generic
// failure. Pack does not enumerate the group's children; that is the caller's
// job via the `complete` discovery hook.
func Pack(words []string) (string, int, error) {
	if len(words) == 0 {
		return "", 0, cli.Hint(errors.New("no command given"), "give the words you would type after monom, as in: mnmd pack db migrate")
	}

	projectRoot, err := root.FindProjectRoot()
	if err != nil {
		return "", 0, err
	}

	dir := projectRoot
	for i, w := range words {
		absPath := filepath.Join(dir, w)
		fi, err := os.Stat(absPath)
		if os.IsNotExist(err) {
			switch matches := discover.StemMatches(dir, w); len(matches) {
			case 0:
				return "", 0, notFound(words[:i+1], absPath)
			case 1:
				return filepath.Join(dir, matches[0]), i + 1, nil
			default:
				full := strings.Join(append(append([]string{}, words[:i]...), matches[0]), " ")
				return "", 0, cli.Hint(
					fmt.Errorf("%q names more than one script: %s", strings.Join(words[:i+1], " "), strings.Join(matches, ", ")),
					fmt.Sprintf("type the full name, as in: monom %s; or rename the scripts so each has its own name", full))
			}
		}
		if err != nil {
			return "", 0, cli.Hint(fmt.Errorf("cannot open %s: %s", absPath, cli.Reason(err)), "check the permissions of that path and of the directories above it")
		}
		if fi.IsDir() {
			dir = absPath
			continue
		}
		if fi.Mode()&0o111 == 0 {
			return "", 0, cli.Hint(fmt.Errorf("%q is not executable: %s", strings.Join(words[:i+1], " "), absPath), "make it executable with: chmod +x "+absPath)
		}
		return absPath, i + 1, nil
	}
	return "", 0, &GroupError{Path: dir}
}

// notFound reports typed words that name nothing, and where to look instead:
// the group they were typed in.
func notFound(typed []string, absPath string) error {
	look := `run "monom" or press Tab to see the commands`
	if group := typed[:len(typed)-1]; len(group) > 0 {
		g := strings.Join(group, " ")
		look = fmt.Sprintf("run %q or press Tab to see the commands in %s", "monom "+g, g)
	}
	return cli.Hint(fmt.Errorf("%q is not a command: there is no %s", strings.Join(typed, " "), absPath), look)
}

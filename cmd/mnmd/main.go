package main

import (
	"bufio"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"github.com/adamgen/monom/internal/args"
	"github.com/adamgen/monom/internal/check"
	"github.com/adamgen/monom/internal/cli"
	"github.com/adamgen/monom/internal/config"
	"github.com/adamgen/monom/internal/debuglog"
	"github.com/adamgen/monom/internal/discover"
	"github.com/adamgen/monom/internal/filter"
	"github.com/adamgen/monom/internal/install"
	"github.com/adamgen/monom/internal/mapfile"
	"github.com/adamgen/monom/internal/pack"
	"github.com/adamgen/monom/internal/root"
)

// version is stamped at build time by build.sh (-ldflags "-X main.version=...").
// A plain `go build` leaves it at "dev".
var version = "dev"

func main() {
	subcommand := ""
	if len(os.Args) >= 2 {
		subcommand = os.Args[1]
	}

	checkNudge(subcommand)

	if subcommand == "" {
		usage()
		os.Exit(cli.ExitCodes.Error)
	}

	debuglog.Log("[mnmd] dispatch: args=(%s)", strings.Join(os.Args[1:], " "))

	var err error
	switch os.Args[1] {
	case "filter":
		runFilter()
		return
	case "root":
		err = runRoot()
	case "pack":
		err = runPack()
	case "discover":
		err = runDiscover()
	case "check":
		err = runCheck()
	case "install":
		err = runInstall()
	case "map":
		err = runMap()
	case "args":
		err = runArgs()
	case "version", "--version":
		fmt.Println(version)
		return
	default:
		debuglog.Log("[mnmd] unknown subcommand: %q", os.Args[1])
		fmt.Fprintf(os.Stderr, "mnmd: unknown subcommand %q\n", os.Args[1])
		usage()
		os.Exit(cli.ExitCodes.Error)
	}

	handleError(os.Args[1], err)
}

func usage() {
	fmt.Fprintln(os.Stderr, "usage: mnmd <subcommand> [args...]")
	fmt.Fprintln(os.Stderr, "subcommands: filter, root, pack, discover, check, install, map, args, version")
}

// checkNudge prints a hint to stderr when the shell integration is not active
// (MONOM_ACTIVE unset), except for `mnmd install` (the user is already acting on
// it) and `mnmd version` (installers and scripts read its stdout and stderr).
func checkNudge(subcommand string) {
	switch subcommand {
	case "install", "version", "--version":
		return
	}
	if os.Getenv("MONOM_ACTIVE") == "" {
		fmt.Fprintln(os.Stderr, "hint: run 'mnmd install' to activate shell integration")
	}
}

// handleError is the uniform error→exit-code dispatch tail. It resolves the
// exit code from a CodedError when present, defaults to ExitCodes.Error
// otherwise. The GroupError code suppresses stderr (it is a payload-free
// signal).
func handleError(sub string, err error) {
	if err == nil {
		return
	}
	code := cli.ExitCodes.Error
	var ce cli.CodedError
	if errors.As(err, &ce) {
		code = ce.ExitCode()
	}
	if code != cli.ExitCodes.GroupError {
		fmt.Fprintf(os.Stderr, "%s: %v\n", errorPrefix(sub), err)
		if hint := cli.HintOf(err); hint != "" {
			fmt.Fprintln(os.Stderr, "hint: "+hint)
		}
	}
	os.Exit(code)
}

// errorPrefix names the command the user typed. pack and root run when the
// user presses Enter on a monom line, so their errors speak as monom.
func errorPrefix(sub string) string {
	switch sub {
	case "pack", "root":
		return "monom"
	}
	return "mnmd " + sub
}

func runFilter() {
	defer func() { recover() }() //nolint:errcheck

	words := splitWords(os.Args[2:])

	var commands []string
	scanner := bufio.NewScanner(os.Stdin)
	for scanner.Scan() {
		line := scanner.Text()
		if line != "" {
			commands = append(commands, line)
		}
	}

	debuglog.Log("[mnmd filter] words=(%s) commands=%d", strings.Join(words, " "), len(commands))

	results := filter.Filter(commands, words)
	for _, r := range results {
		fmt.Println(r)
	}
	debuglog.Log("[mnmd filter] returning %d token(s): (%s)", len(results), strings.Join(results, " "))
	os.Exit(cli.ExitCodes.Success)
}

func runRoot() error {
	projectRoot, err := root.FindProjectRoot()
	if err != nil {
		debuglog.Log("[mnmd root] failed: %v", err)
		return cli.WrapError(err)
	}
	debuglog.Log("[mnmd root] found: %s", projectRoot)
	fmt.Println(projectRoot)
	return nil
}

// splitWords returns a subcommand's words. `--split <text>` first stands for
// the words of text, split on whitespace and taken literally: how monom hands
// over a run hook's flat output, so no shell expands a * or ? in it.
func splitWords(argv []string) []string {
	if len(argv) >= 2 && argv[0] == "--split" {
		return append(strings.Fields(argv[1]), argv[2:]...)
	}
	return argv
}

func runPack() error {
	split := len(os.Args) > 2 && os.Args[2] == "--split"
	words := splitWords(os.Args[2:])
	debuglog.Log("[mnmd pack] words=(%s)", strings.Join(words, " "))
	absPath, used, err := pack.Pack(words)
	if err != nil {
		var ge *pack.GroupError
		if errors.As(err, &ge) {
			debuglog.Log("[mnmd pack] command group: %s", ge.Path)
			return err
		}
		debuglog.Log("[mnmd pack] failed: %v", err)
		return cli.WrapError(err)
	}
	debuglog.Log("[mnmd pack] resolved: %s (%d of %d words)", absPath, used, len(words))
	fmt.Println(absPath)
	switch {
	case used == len(words):
	case split:
		// The caller has only the text: print the arguments, one per line.
		// Split words hold no whitespace, so a line is exactly one word.
		for _, w := range words[used:] {
			fmt.Println(w)
		}
	default:
		// The caller has the words: say how many named the command.
		fmt.Println(used)
	}
	return nil
}

// runDiscover prints the registered command paths found by default discovery,
// in the same format as the `complete` hook.
func runDiscover() error {
	projectRoot, err := root.FindProjectRoot()
	if err != nil {
		debuglog.Log("[mnmd discover] no root: %v", err)
		return cli.WrapError(err)
	}
	cfg, err := config.Load(filepath.Join(projectRoot, root.ConfigFileName))
	if err != nil {
		debuglog.Log("[mnmd discover] config: %v", err)
		return cli.WrapError(err)
	}
	// A hook script's settings come from its config hook. The shell only calls
	// discover when the complete hook printed nothing, so this runs at most
	// one extra hook per Tab, and only in hook projects without a complete.
	settings := cfg.ProjectSettings()
	res := discover.Discover(projectRoot, cfg.Declared, settings)
	debuglog.Log("[mnmd discover] root=%s registered=%d skipped=%d", projectRoot, len(res.Commands), len(res.Skipped))
	for _, p := range res.Paths() {
		fmt.Println(p)
	}
	return nil
}

// runCheck is the doctor. Warnings are printed but never fail the run; any
// error-severity problem makes it exit non-zero.
func runCheck() error {
	projectRoot, rootErr := root.FindProjectRoot()
	userConfig := os.Getenv("_MONOM_USER_CONFIG")
	if userConfig == "" {
		if rootErr != nil {
			debuglog.Log("[mnmd check] no root: %v", rootErr)
			return cli.WrapError(rootErr)
		}
		userConfig = filepath.Join(projectRoot, root.ConfigFileName)
	}
	debuglog.Log("[mnmd check] root=%s config=%s", projectRoot, userConfig)

	report, err := check.Check(check.Input{
		Root:         projectRoot,
		UserConfig:   userConfig,
		UserSeverity: os.Getenv(check.UserSeverityEnv),
	})
	if errors.Is(err, check.ErrNoRoot) {
		err = rootErr
	}
	if err != nil {
		debuglog.Log("[mnmd check] failed: %v", err)
		return cli.WrapError(err)
	}

	for _, p := range report.Problems {
		fmt.Println(p)
	}
	errs := report.Count(config.SeverityError)
	warns := report.Count(config.SeverityWarning)
	debuglog.Log("[mnmd check] commands=%d errors=%d warnings=%d", len(report.Commands), errs, warns)
	if errs > 0 {
		return cli.WrapError(fmt.Errorf("%s, %s (listed above)", count(errs, "error"), count(warns, "warning")))
	}
	summary := fmt.Sprintf("✔ %s OK", count(len(report.Commands), "command"))
	if report.Discovered {
		summary += " (default discovery)"
	}
	if warns > 0 {
		summary += ", " + count(warns, "warning")
	}
	fmt.Println(summary)
	return nil
}

// runMap dispatches `mnmd map <complete|resolve>` — the command-map backend
// for the user config's `complete` and `run` hooks. See internal/mapfile.
func runMap() error {
	if len(os.Args) < 3 {
		return cli.WrapError(fmt.Errorf("usage: mnmd map <complete|resolve> [words...]"))
	}

	projectRoot, err := root.FindProjectRoot()
	if err != nil {
		debuglog.Log("[mnmd map] no project root: %v", err)
		return cli.WrapError(err)
	}
	m, err := mapfile.Load(projectRoot)
	if err != nil {
		debuglog.Log("[mnmd map] load failed: %v", err)
		return cli.WrapError(err)
	}

	switch os.Args[2] {
	case "complete":
		paths := mapfile.Complete(m)
		debuglog.Log("[mnmd map complete] %d command(s)", len(paths))
		for _, p := range paths {
			fmt.Println(p)
		}
		return nil
	case "resolve":
		words := os.Args[3:]
		out, err := mapfile.Resolve(m, words)
		if err != nil {
			debuglog.Log("[mnmd map resolve] words=(%s): %v", strings.Join(words, " "), err)
			return err // GroupError carries exit 3; stderr stays empty per the group signal
		}
		debuglog.Log("[mnmd map resolve] words=(%s) -> %q", strings.Join(words, " "), out)
		if out != "" {
			fmt.Println(out)
		}
		return nil
	default:
		return cli.WrapError(fmt.Errorf("unknown map subcommand %q (expected complete or resolve)", os.Args[2]))
	}
}

// runArgs prints one flag's value from a command script's arguments. A value
// flag that is absent prints nothing; a boolean prints true or false.
func runArgs() error {
	spec, rest, err := args.ParseSpec(os.Args[2:])
	if err != nil {
		return cli.WrapError(err)
	}
	value, found, err := args.Lookup(spec, rest)
	if err != nil {
		return cli.WrapError(err)
	}
	if found || spec.Boolean {
		fmt.Println(value)
	}
	return nil
}

func runInstall() error {
	exe, err := os.Executable()
	if err != nil {
		return cli.WrapError(cli.Hint(errors.New("cannot find the path of the running mnmd binary"),
			"run mnmd by its full path, from a monom release or checkout"))
	}
	if err := install.Run(exe); err != nil {
		return cli.WrapError(err)
	}
	return nil
}

// count is "1 error" or "2 errors".
func count(n int, noun string) string {
	if n == 1 {
		return "1 " + noun
	}
	return fmt.Sprintf("%d %ss", n, noun)
}

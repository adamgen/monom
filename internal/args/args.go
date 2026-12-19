// Package args implements `mnmd args`: reading one flag from a command
// script's arguments, so scripts in any language parse flags the same way.
package args

import (
	"errors"
	"fmt"
	"regexp"
	"strings"
)

// Spec is what `mnmd args` was asked to read.
type Spec struct {
	Name    string // the long name, without --
	Short   string // an optional one-character alias, without -
	Boolean bool   // a presence flag: --name, --no-name
}

var namePattern = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9_-]*$`)

// Usage is the subcommand's usage line.
const Usage = "usage: mnmd args [--boolean] [--short <char>] <name> -- [args...]"

// ParseSpec reads the subcommand's own arguments: modifiers, the flag name,
// then `--` and the arguments to search, which it returns.
func ParseSpec(argv []string) (Spec, []string, error) {
	var spec Spec
	i := 0
	for ; i < len(argv); i++ {
		switch argv[i] {
		case "--boolean":
			spec.Boolean = true
			continue
		case "--short":
			if i+1 >= len(argv) || len([]rune(argv[i+1])) != 1 {
				return spec, nil, errors.New("--short takes one character, as in: --short e")
			}
			i++
			spec.Short = argv[i]
			continue
		}
		break
	}
	if i >= len(argv) || argv[i] == "--" {
		return spec, nil, errors.New(Usage)
	}
	spec.Name = argv[i]
	if !namePattern.MatchString(spec.Name) {
		return spec, nil, fmt.Errorf("invalid flag name %q: use letters, digits, - and _", spec.Name)
	}
	if i+1 >= len(argv) || argv[i+1] != "--" {
		return spec, nil, errors.New(Usage)
	}
	return spec, argv[i+2:], nil
}

// Lookup returns the flag's value in args and whether it was given. A value
// flag is --name=value, --name value or -c value; a boolean flag is --name or
// -c (true) and --no-name (false). The last occurrence wins, and a bare --
// ends the flags: what follows it is positional.
func Lookup(spec Spec, args []string) (string, bool, error) {
	long, short := "--"+spec.Name, ""
	if spec.Short != "" {
		short = "-" + spec.Short
	}
	value, found := "", false
	for i := 0; i < len(args); i++ {
		a := args[i]
		if a == "--" {
			break
		}
		if spec.Boolean {
			switch a {
			case long, short:
				value, found = "true", true
			case "--no-" + spec.Name:
				value, found = "false", true
			}
			continue
		}
		switch {
		case strings.HasPrefix(a, long+"="):
			value, found = strings.TrimPrefix(a, long+"="), true
		case a == long || (short != "" && a == short):
			if i+1 >= len(args) {
				return "", false, fmt.Errorf("%s needs a value: %s <value>", a, a)
			}
			i++
			value, found = args[i], true
		}
	}
	if spec.Boolean && !found {
		value = "false"
	}
	return value, found, nil
}

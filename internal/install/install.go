package install

import (
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"github.com/adamgen/monom/internal/cli"
)

// Run executes `mnmd install`: detects the user's shell, resolves the
// src/monom path relative to the running binary, and appends a source line
// to the appropriate rc/profile file if not already present.
func Run(executable string) error {
	srcMonom, err := resolveSrcMonom(executable)
	if err != nil {
		return cli.Hint(fmt.Errorf("cannot find src/monom next to the mnmd binary: %s", cli.Reason(err)),
			"run the mnmd of a monom release or checkout, which keeps bin/ and src/ together")
	}
	byHand := fmt.Sprintf("add this line to your shell's rc file yourself: source %q", srcMonom)

	rcFile, err := rcFileForShell(os.Getenv("SHELL"))
	if err != nil {
		return cli.Hint(err, byHand)
	}

	installed, err := alreadyInstalled(rcFile, srcMonom)
	if err != nil {
		return cli.Hint(fmt.Errorf("cannot read %s: %s", rcFile, cli.Reason(err)), "check its permissions, or "+byHand)
	}
	if installed {
		fmt.Println("already installed")
		return nil
	}

	if err := appendSourceLine(rcFile, srcMonom); err != nil {
		return cli.Hint(fmt.Errorf("cannot write to %s: %s", rcFile, cli.Reason(err)), "check its permissions, or "+byHand)
	}

	fmt.Printf("added to %s\n", rcFile)
	fmt.Println("restart your shell or run: source " + rcFile)
	return nil
}

// resolveSrcMonom returns the absolute path to src/monom relative to the
// real location of the running binary (symlinks resolved), moved from a
// Homebrew keg to the keg's stable opt path when there is one.
func resolveSrcMonom(executable string) (string, error) {
	real, err := filepath.EvalSymlinks(executable)
	if err != nil {
		return "", err
	}
	root := filepath.Dir(filepath.Dir(real))
	return filepath.Join(homebrewOptPath(root), "src", "monom"), nil
}

// homebrewOptPath maps a path inside a Homebrew keg,
// <prefix>/Cellar/<formula>/<version>/<rest>, to <prefix>/opt/<formula>/<rest>.
// The keg directory is deleted by `brew cleanup` after an upgrade, while the
// opt symlink always points at the current keg. The path is returned
// unchanged unless <prefix>/opt/<formula> exists and resolves to that keg.
func homebrewOptPath(path string) string {
	parts := strings.Split(filepath.Clean(path), string(filepath.Separator))
	for i := len(parts) - 3; i >= 2; i-- {
		if parts[i] != "Cellar" {
			continue
		}
		prefix := strings.Join(parts[:i], string(filepath.Separator))
		formula := parts[i+1]
		keg := filepath.Join(prefix, "Cellar", formula, parts[i+2])
		opt := filepath.Join(prefix, "opt", formula)
		target, err := filepath.EvalSymlinks(opt)
		if err != nil || target != keg {
			return path
		}
		return filepath.Join(append([]string{opt}, parts[i+3:]...)...)
	}
	return path
}

// rcFileForShell returns the rc/profile file path for the given $SHELL value.
func rcFileForShell(shell string) (string, error) {
	home, err := os.UserHomeDir()
	if err != nil {
		return "", errors.New("$HOME is not set, so there is no rc file to add the source line to")
	}

	switch {
	case strings.HasSuffix(shell, "/zsh"):
		return filepath.Join(home, ".zshrc"), nil
	case strings.HasSuffix(shell, "/bash"):
		// On macOS, login shells source .bash_profile but not .bashrc.
		// Prefer .bash_profile so the integration loads for interactive use.
		profile := filepath.Join(home, ".bash_profile")
		if _, err := os.Stat(profile); err == nil {
			return profile, nil
		}
		return filepath.Join(home, ".bashrc"), nil
	default:
		return "", fmt.Errorf("unsupported shell: $SHELL is %q, and monom supports only zsh and bash", shell)
	}
}

// alreadyInstalled reports whether rcFile already contains a line referencing srcMonom.
func alreadyInstalled(rcFile, srcMonom string) (bool, error) {
	data, err := os.ReadFile(rcFile)
	if err != nil {
		if os.IsNotExist(err) {
			return false, nil
		}
		return false, err
	}
	for _, line := range strings.Split(string(data), "\n") {
		if strings.HasPrefix(strings.TrimSpace(line), "#") {
			continue
		}
		if strings.Contains(line, srcMonom) {
			return true, nil
		}
	}
	return false, nil
}

// appendSourceLine appends `source "<srcMonom>"` to rcFile, prepending a
// newline if the file does not already end with one.
func appendSourceLine(rcFile, srcMonom string) error {
	f, err := os.OpenFile(rcFile, os.O_APPEND|os.O_CREATE|os.O_WRONLY, 0644)
	if err != nil {
		return err
	}
	defer f.Close()

	prefix := needsLeadingNewline(rcFile)

	line := fmt.Sprintf(`source "%s"`, srcMonom)
	if prefix {
		_, err = fmt.Fprintf(f, "\n%s\n", line)
	} else {
		_, err = fmt.Fprintf(f, "%s\n", line)
	}
	return err
}

// needsLeadingNewline returns true when rcFile exists and its last byte is not '\n'.
func needsLeadingNewline(rcFile string) bool {
	f, err := os.Open(rcFile)
	if err != nil {
		return false
	}
	defer f.Close()

	info, err := f.Stat()
	if err != nil || info.Size() == 0 {
		return false
	}

	buf := make([]byte, 1)
	if _, err := f.ReadAt(buf, info.Size()-1); err != nil {
		return false
	}
	return buf[0] != '\n'
}

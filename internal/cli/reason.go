package cli

import (
	"errors"
	"io/fs"
	"syscall"
)

// Reason describes a filesystem error in monom's own words. User-facing
// messages use it instead of the error's text, which is the language
// runtime's and the OS's wording (`stat /x: not a directory`): the message
// is part of the contract, and another implementation could not reproduce
// that text.
func Reason(err error) string {
	switch {
	case errors.Is(err, fs.ErrNotExist):
		return "does not exist"
	case errors.Is(err, fs.ErrPermission):
		return "permission denied"
	case errors.Is(err, syscall.ENOTDIR):
		return "a parent is not a directory"
	case errors.Is(err, syscall.EISDIR):
		return "is a directory"
	}
	return "cannot be read"
}

package discover

import (
	"os"
	"path/filepath"
	"reflect"
	"testing"

	"github.com/adamgen/monom/internal/config"
)

// Discovery's behavior is specified by the declarative cases in
// tests/cases/mnmd_discover.yaml. This one needs a directory the test user
// cannot read, which a committed fixture can't carry (git keeps no directory
// modes) and a root user can always read.
func TestDiscover_UnreadableDirectoryIsRecordedAndSkipped(t *testing.T) {
	if os.Geteuid() == 0 {
		t.Skip("root can read any directory")
	}
	root := t.TempDir()
	locked := filepath.Join(root, "locked")
	if err := os.MkdirAll(locked, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(locked, "cmd"), []byte("#!/bin/sh\n"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.Chmod(locked, 0o000); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { os.Chmod(locked, 0o755) })

	res := Discover(root, nil, config.Settings{})
	if !reflect.DeepEqual(res.Unreadable, []string{"locked"}) {
		t.Errorf("unreadable = %v, want [locked]", res.Unreadable)
	}
}

package config

import (
	"strings"
	"testing"
)

// The config file's behavior is specified by the declarative cases in
// tests/cases/ (mnmd_check.yaml, mnmd_discover.yaml). This guards a Go slice
// detail no case can reach: merging two overrides into one base must not let
// the second overwrite the first through the base's spare capacity.
func TestSettingsMerge_HidePatternsAppendWithoutAliasing(t *testing.T) {
	base := Settings{Hide: make([]string, 1, 4)}
	base.Hide[0] = "a"
	x := base.Merge(Settings{Hide: []string{"b"}})
	y := base.Merge(Settings{Hide: []string{"c"}})
	if strings.Join(x.Hide, ",") != "a,b" || strings.Join(y.Hide, ",") != "a,c" {
		t.Errorf("x=%v y=%v", x.Hide, y.Hide)
	}
}

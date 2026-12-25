package buildclue_test

import (
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"reflect"
	"slices"
	"testing"

	buildclue "github.com/scrawlee/buildclue/go"
)

func TestMachinesSharedByEveryLanguage(t *testing.T) {
	text, err := os.ReadFile("../fixtures/machines.json")
	if err != nil {
		t.Fatal(err)
	}
	var cases []struct {
		Name     string
		Files    map[string]string
		Machine  buildclue.Machine
		Expected []buildclue.Finding
	}
	if err := json.Unmarshal(text, &cases); err != nil {
		t.Fatal(err)
	}
	for _, c := range cases {
		t.Run(c.Name, func(t *testing.T) {
			found, err := buildclue.Diagnose(c.Files, nil, c.Machine, buildclue.Options{})
			if c.Expected == nil {
				if !errors.Is(err, buildclue.ErrNoSite) {
					t.Errorf("got %v", err)
				}
			} else if err != nil || !reflect.DeepEqual(found, c.Expected) {
				t.Errorf("got %+v, %v\nwant %+v", found, err, c.Expected)
			}
		})
	}
}

func TestDiagnoseDir(t *testing.T) {
	dir := t.TempDir()
	for name, text := range map[string]string{
		"package.json": `{"devDependencies":{"vite":"8"}}`,
		".env.example": "KEY_OF_THE_TEST=",
	} {
		if err := os.WriteFile(filepath.Join(dir, name), []byte(text), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	findings, err := buildclue.DiagnoseDir(t.Context(), dir, buildclue.Options{})
	if err != nil {
		t.Fatal(err)
	}
	for _, code := range []buildclue.FindingCode{buildclue.NotInstalled, buildclue.EnvMissing} {
		if !slices.ContainsFunc(findings, func(f buildclue.Finding) bool { return f.Code == code }) {
			t.Errorf("no %s in %+v", code, findings)
		}
	}
}

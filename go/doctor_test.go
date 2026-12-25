package sitescout_test

import (
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"reflect"
	"slices"
	"testing"

	sitescout "github.com/scrawlee/sitescout/go"
)

func TestMachinesSharedByEveryLanguage(t *testing.T) {
	text, err := os.ReadFile("../fixtures/machines.json")
	if err != nil {
		t.Fatal(err)
	}
	var cases []struct {
		Name     string
		Files    map[string]string
		Machine  sitescout.Machine
		Expected []sitescout.Finding
	}
	if err := json.Unmarshal(text, &cases); err != nil {
		t.Fatal(err)
	}
	for _, c := range cases {
		t.Run(c.Name, func(t *testing.T) {
			found, err := sitescout.Diagnose(c.Files, nil, c.Machine, sitescout.Options{})
			if c.Expected == nil {
				if !errors.Is(err, sitescout.ErrNoSite) {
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
	findings, err := sitescout.DiagnoseDir(t.Context(), dir, sitescout.Options{})
	if err != nil {
		t.Fatal(err)
	}
	for _, code := range []sitescout.FindingCode{sitescout.NotInstalled, sitescout.EnvMissing} {
		if !slices.ContainsFunc(findings, func(f sitescout.Finding) bool { return f.Code == code }) {
			t.Errorf("no %s in %+v", code, findings)
		}
	}
}

package sitescout_test

import (
	"encoding/json"
	"os"
	"reflect"
	"testing"
	"testing/fstest"

	sitescout "github.com/scrawlee/sitescout/go"
)

func TestProblemsSharedByEveryLanguage(t *testing.T) {
	text, err := os.ReadFile("../fixtures/checks.json")
	if err != nil {
		t.Fatal(err)
	}
	var cases []struct {
		Name     string
		Files    map[string]string
		Paths    []string
		Options  sitescout.CheckOptions
		Expected []sitescout.Problem
	}
	if err := json.Unmarshal(text, &cases); err != nil {
		t.Fatal(err)
	}
	for _, c := range cases {
		t.Run(c.Name, func(t *testing.T) {
			found, err := sitescout.Check(c.Files, c.Paths, c.Options)
			if err != nil || !reflect.DeepEqual(found, c.Expected) {
				t.Errorf("got %+v, %v\nwant %+v", found, err, c.Expected)
			}
		})
	}
}

func TestCheckFS(t *testing.T) {
	site := fstest.MapFS{
		"index.html":        {Data: []byte("<script src=node_modules/a.js></script><img src=b.png>")},
		"node_modules/a.js": {},
	}
	problems, err := sitescout.CheckFS(site, sitescout.CheckOptions{})
	if err != nil || len(problems) != 1 || problems[0].Target != "b.png" || problems[0].Severity != sitescout.SeverityError {
		t.Errorf("got %+v, %v", problems, err)
	}
}

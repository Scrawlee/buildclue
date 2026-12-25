package sitescout_test

import (
	"encoding/json"
	"os"
	"reflect"
	"testing"

	sitescout "github.com/scrawlee/sitescout/go"
)

func TestCausesSharedByEveryLanguage(t *testing.T) {
	text, err := os.ReadFile("../fixtures/logs.json")
	if err != nil {
		t.Fatal(err)
	}
	var cases []struct {
		Name     string
		Output   string
		Expected []sitescout.Cause
	}
	if err := json.Unmarshal(text, &cases); err != nil {
		t.Fatal(err)
	}
	for _, c := range cases {
		t.Run(c.Name, func(t *testing.T) {
			found, err := sitescout.Explain(c.Output)
			if err != nil || !reflect.DeepEqual(found, c.Expected) {
				t.Errorf("got %+v, %v\nwant %+v", found, err, c.Expected)
			}
		})
	}
}

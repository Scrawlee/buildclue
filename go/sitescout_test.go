package sitescout_test

import (
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"os"
	"reflect"
	"sync"
	"testing"
	"testing/fstest"

	sitescout "github.com/scrawlee/sitescout/go"
)

const vite = `{"scripts":{"build":"vite build"},"devDependencies":{"vite":"^8.0.0"}}`

func Example() {
	site, err := sitescout.Detect(map[string]string{"package.json": vite}, nil, sitescout.Options{})
	if err != nil {
		panic(err)
	}
	fmt.Println(site.Framework.Name, "|", site.BuildCommand, "|", *site.OutputDir)
	// Output: Vite | npm run build | dist
}

func TestAnswersSharedByEveryLanguage(t *testing.T) {
	text, err := os.ReadFile("../fixtures/cases.json")
	if err != nil {
		t.Fatal(err)
	}
	var cases []struct {
		Name     string
		Files    map[string]string
		Paths    []string
		Options  sitescout.Options
		Expected []sitescout.Detection
	}
	if err := json.Unmarshal(text, &cases); err != nil {
		t.Fatal(err)
	}
	for _, c := range cases {
		t.Run(c.Name, func(t *testing.T) {
			found, err := sitescout.DetectAll(c.Files, c.Paths, c.Options)
			if err != nil {
				t.Fatal(err)
			}
			if !reflect.DeepEqual(found, c.Expected) {
				t.Errorf("got %+v\nwant %+v", found, c.Expected)
			}
			first, err := sitescout.Detect(c.Files, c.Paths, c.Options)
			if len(c.Expected) == 0 {
				if !errors.Is(err, sitescout.ErrNoSite) {
					t.Errorf("got %v, want ErrNoSite", err)
				}
			} else if err != nil || !reflect.DeepEqual(*first, c.Expected[0]) {
				t.Errorf("got %+v, %v", first, err)
			}
		})
	}
}

func TestFS(t *testing.T) {
	project := fstest.MapFS{
		"web/package.json":                    {Data: []byte(vite)},
		"web/vite.config.ts":                  {Data: []byte("export default { build: { outDir: 'dïst' } }")},
		"web/node_modules/astro/package.json": {Data: []byte("{}")},
	}
	site, err := sitescout.DetectFS(project, sitescout.Options{})
	if err != nil {
		t.Fatal(err)
	}
	if site.RootDir != "web" || *site.OutputDir != "dïst" {
		t.Errorf("got %+v", site)
	}
	if _, err := sitescout.DetectDir("missing", sitescout.Options{}); !errors.Is(err, fs.ErrNotExist) {
		t.Errorf("got %v, want ErrNotExist", err)
	}
}

func TestBadOptions(t *testing.T) {
	_, err := sitescout.Detect(nil, nil, sitescout.Options{Tools: []sitescout.Tool{"cobol"}})
	if err == nil || errors.Is(err, sitescout.ErrNoSite) {
		t.Errorf("got %v", err)
	}
}

func TestConcurrentCalls(t *testing.T) {
	var group sync.WaitGroup
	for range 200 {
		group.Go(func() {
			site, err := sitescout.Detect(map[string]string{"package.json": vite}, nil, sitescout.Options{})
			if err != nil || site.Framework.ID != "vite" {
				t.Errorf("got %+v, %v", site, err)
			}
		})
	}
	group.Wait()
}

func BenchmarkDetect(b *testing.B) {
	files := map[string]string{"package.json": vite}
	for b.Loop() {
		if _, err := sitescout.Detect(files, nil, sitescout.Options{}); err != nil {
			b.Fatal(err)
		}
	}
}

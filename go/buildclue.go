// Package buildclue finds how to build a web project from its files: the
// folder it is in, its framework, the install and build commands, the folder
// the static site lands in, the Node version it needs, how to start it and how to
// test it. Nothing is executed.
//
// The detection is the Rust crate of the same name, embedded as WebAssembly
// and run in the process by wazero: no cgo, no program to install.
package buildclue

import (
	"errors"
	"io"
	"io/fs"
	"os"
	"path"
	"slices"
	"strings"
)

// ErrNoSite is returned when nothing looks like a site.
var ErrNoSite = errors.New("buildclue: no site found")

// A Tool is something the commands need installed.
type Tool string

const (
	Node    Tool = "node"
	Bun     Tool = "bun"
	Deno    Tool = "deno"
	Python  Tool = "python"
	Ruby    Tool = "ruby"
	Go      Tool = "go"
	Rust    Tool = "rust"
	Hugo    Tool = "hugo"
	Zola    Tool = "zola"
	Quarto  Tool = "quarto"
	Flutter Tool = "flutter"
	Dotnet  Tool = "dotnet"
)

// A WarningCode says what a [Warning] is about.
type WarningCode string

const (
	// NeedsStaticConfig: the project renders on a server, a setting must change to get static files.
	NeedsStaticConfig WarningCode = "needs_static_config"
	// NoIndex: the site has no index.html, another file must answer every address.
	NoIndex WarningCode = "no_index"
	// OutputUnclear: the output folder is set by code that cannot be read.
	OutputUnclear WarningCode = "output_unclear"
	// BuildUnclear: nothing tells how to build the project.
	BuildUnclear WarningCode = "build_unclear"
	// ExportFirst: the project must be exported from its own editor first.
	ExportFirst WarningCode = "export_first"
	// NodePinIgnored: the pinned Node version is not available or not accepted, another one was chosen.
	NodePinIgnored WarningCode = "node_pin_ignored"
	// NodeUnavailable: no available Node version suits the project.
	NodeUnavailable WarningCode = "node_unavailable"
	// ToolUnavailable: the project needs a tool missing from Options.Tools.
	ToolUnavailable WarningCode = "tool_unavailable"
	// RuleIgnored: redirects or headers of the hosting file have no equivalent elsewhere.
	RuleIgnored WarningCode = "rule_ignored"
)

// Confidence is how sure a [Detection] is.
type Confidence string

const (
	Low    Confidence = "low"
	Medium Confidence = "medium"
	High   Confidence = "high"
)

// Options say what the machine that will run the build offers. The zero value
// assumes every tool and the Node versions in use today.
type Options struct {
	// Root looks at this folder only, instead of searching for the project.
	// "." is the top.
	Root string
	// NodeVersions are the Node majors available, the preferred ones first.
	NodeVersions []int
	// Tools are the tools installed. Nil means no limit.
	Tools []Tool
}

// A Detection is how to build one project.
type Detection struct {
	Framework Framework `json:"framework"`
	// ProjectDir is the folder of the project's own files ("": the top).
	ProjectDir string `json:"projectDir"`
	// RootDir is the folder to run the commands in: ProjectDir, or the
	// workspace root above it.
	RootDir string `json:"rootDir"`
	// InstallCommand is for sh, and empty when there is nothing to install.
	InstallCommand string `json:"installCommand"`
	// BuildCommand is for sh, and empty when there is nothing to build.
	BuildCommand string `json:"buildCommand"`
	// OutputDir is where the static site lands, relative to RootDir ("":
	// RootDir itself). Nil with a build command: could not be told. Nil
	// without one: the files are the site.
	OutputDir *string `json:"outputDir"`
	// BasePath is the path the site expects to be served under ("/docs/"), if any.
	BasePath string `json:"basePath"`
	// PackageManager is nil outside Node projects.
	PackageManager *PackageManager `json:"packageManager"`
	// NodeVersion is the Node major to use, or 0.
	NodeVersion int `json:"nodeVersion"`
	// Tools are what the commands need installed.
	Tools []Tool `json:"tools"`
	// Dev is how to work on it, or try it, on one's own machine, if known.
	Dev   *Dev        `json:"dev"`
	Tests []TestSuite `json:"tests"`
	// Env are the environment variables its example file lists. Values are never given.
	Env []EnvVariable `json:"env"`
	// Services run beside it, from the project's Docker Compose file.
	Services []Service `json:"services"`
	// Redirects are the redirects and rewrites, in one syntax whatever the
	// host. The first that fits an address wins.
	Redirects []Redirect `json:"redirects"`
	// Headers are to be added to the answers, in the same syntax.
	Headers []HeaderRule `json:"headers"`
	// HostingFile is the file (netlify.toml...) some values come from, if any.
	HostingFile string `json:"hostingFile"`
	// Sources are the files the values were read in, by their JSON names:
	// "outputDir", "buildCommand"... A value that is not listed is the usual
	// one of the framework.
	Sources    map[string]string `json:"sources"`
	Confidence Confidence        `json:"confidence"`
	Warnings   []Warning         `json:"warnings"`
}

// A Framework is what a project is made with.
type Framework struct {
	// ID is stable, for code: "vite", "sveltekit", "hugo", "static"...
	ID string `json:"id"`
	// Name is for people: "Vite", "SvelteKit"...
	Name string `json:"name"`
}

// A PackageManager is npm, pnpm, yarn or bun.
type PackageManager struct {
	Name string `json:"name"`
	// Version is the one the project asks for or its lockfile needs, if any.
	Version string `json:"version"`
}

// A Warning is something the owner of the project should know.
type Warning struct {
	Code WarningCode `json:"code"`
	// Message is in English, for the person who owns the project.
	Message string `json:"message"`
	// Fix is what to change in the project to solve it, if known.
	Fix *Fix `json:"fix"`
}

// A Fix is a change that solves a [Warning]. What does not apply is empty.
type Fix struct {
	// Command is to run first.
	Command string `json:"command"`
	// File is the file to change, which may not exist yet.
	File string `json:"file"`
	// Code is what to have in that file: the setting, not the whole file.
	Code string `json:"code"`
}

// Dev is a development server.
type Dev struct {
	// Command starts it, from RootDir, once installed.
	Command string `json:"command"`
	// URL is where it answers, or empty when that could not be told.
	URL string `json:"url"`
}

// A TestKind says what a [TestSuite] tests.
type TestKind string

const (
	Unit TestKind = "unit"
	// EndToEnd: in a browser, on the whole site.
	EndToEnd TestKind = "end-to-end"
)

// A TestSuite is one way the project is tested.
type TestSuite struct {
	// ID is stable, for code: "vitest", "playwright"...
	ID string `json:"id"`
	// Name is for people: "Vitest", "Playwright"...
	Name string   `json:"name"`
	Kind TestKind `json:"kind"`
	// Command runs every test once, from RootDir, once installed.
	Command string `json:"command"`
	// SetupCommand is to run once before, such as the download of
	// Playwright's browsers. Empty when there is none.
	SetupCommand string `json:"setupCommand"`
}

// A Service is a database, an API... that the project expects to find running.
type Service struct {
	Name string `json:"name"`
	// Image is the Docker image, such as "postgres:18". Empty: built by the project.
	Image string `json:"image"`
	// Port is the one on the machine, or 0 when it has none that is known.
	Port int `json:"port"`
	// Command starts it, from RootDir.
	Command string `json:"command"`
	// File is the Docker Compose file.
	File string `json:"file"`
}

// A Redirect is another answer for some addresses.
type Redirect struct {
	// From is "/old/*" or "/blog/:slug": "*" is the whole end of the address,
	// "/" included, and ":name" one part of it.
	From string `json:"from"`
	// To is "/new/:splat", where ":splat" is what "*" was, or another site.
	To string `json:"to"`
	// Status 200 shows To without changing the address (a rewrite), 3xx sends there.
	Status int `json:"status"`
	// Force: even where the site has a file. Otherwise, the file wins.
	Force bool `json:"force"`
}

// A HeaderRule is the headers of the answers for some addresses.
type HeaderRule struct {
	// Path is "/assets/*" or "/*.js": "*" is any text, "/" included.
	Path   string            `json:"path"`
	Values map[string]string `json:"values"`
}

// An EnvVariable is an environment variable the project expects.
type EnvVariable struct {
	Name string `json:"name"`
	// HasExample is false when the variable has to be filled in.
	HasExample bool `json:"hasExample"`
	// File is the example file.
	File string `json:"file"`
}

// A FileRequest is a file whose contents matter.
type FileRequest struct {
	Path string `json:"path"`
	// MaxBytes: reading only the first bytes is fine for a longer file.
	MaxBytes int `json:"maxBytes"`
}

// Detect returns the site of a project, or [ErrNoSite]. files holds contents
// by path, relative to the top of the project; paths are every other path known.
func Detect(files map[string]string, paths []string, options Options) (*Detection, error) {
	var site *Detection
	if err := call("detect", files, paths, options.given(), &site); err != nil {
		return nil, err
	}
	if site == nil {
		return nil, ErrNoSite
	}
	return site, nil
}

// DetectAll returns every site of a repository, the most likely first.
func DetectAll(files map[string]string, paths []string, options Options) ([]Detection, error) {
	var sites []Detection
	err := call("detect_all", files, paths, options.given(), &sites)
	return sites, err
}

// FilesToRead returns the files [Detect] needs the contents of, among paths.
func FilesToRead(paths []string, options Options) ([]FileRequest, error) {
	var files []FileRequest
	err := call("files_to_read", nil, paths, options.given(), &files)
	return files, err
}

// DetectFS is [Detect] for a file system, such as os.DirFS("my-project").
func DetectFS(fsys fs.FS, options Options) (*Detection, error) {
	files, paths, err := read(fsys, options)
	if err != nil {
		return nil, err
	}
	return Detect(files, paths, options)
}

// DetectAllFS is [DetectAll] for a file system.
func DetectAllFS(fsys fs.FS, options Options) ([]Detection, error) {
	files, paths, err := read(fsys, options)
	if err != nil {
		return nil, err
	}
	return DetectAll(files, paths, options)
}

// DetectDir is [Detect] for a folder of the disk.
func DetectDir(dir string, options Options) (*Detection, error) {
	return DetectFS(os.DirFS(dir), options)
}

const maxPaths = 100_000

// skipped are folders of dependencies, caches and version control.
var skipped = []string{"node_modules", ".git", ".venv", "venv", "target", ".next", ".cache"}

// read lists every path, and reads the files that matter.
func read(fsys fs.FS, options Options) (map[string]string, []string, error) {
	paths, err := list(fsys, skipped)
	if err != nil {
		return nil, nil, err
	}
	wanted, err := FilesToRead(paths, options)
	if err != nil {
		return nil, nil, err
	}
	return contents(fsys, wanted), paths, nil
}

func list(fsys fs.FS, skipped []string) ([]string, error) {
	var paths []string
	err := fs.WalkDir(fsys, ".", func(p string, entry fs.DirEntry, err error) error {
		if err != nil {
			// The top must be readable, a folder inside may not be.
			if p == "." {
				return err
			}
			return nil
		}
		if entry.IsDir() {
			if slices.Contains(skipped, path.Base(p)) {
				return fs.SkipDir
			}
			return nil
		}
		if entry.Type().IsRegular() {
			paths = append(paths, p)
		}
		if len(paths) > maxPaths {
			return fs.SkipAll
		}
		return nil
	})
	return paths, err
}

func contents(fsys fs.FS, wanted []FileRequest) map[string]string {
	files := make(map[string]string, len(wanted))
	for _, w := range wanted {
		if contents, err := start(fsys, w); err == nil {
			files[w.Path] = contents
		}
	}
	return files
}

// start reads the first bytes of a file.
func start(fsys fs.FS, wanted FileRequest) (string, error) {
	file, err := fsys.Open(wanted.Path)
	if err != nil {
		return "", err
	}
	defer file.Close()
	contents, err := io.ReadAll(io.LimitReader(file, int64(wanted.MaxBytes)))
	return strings.ToValidUTF8(string(contents), "\uFFFD"), err
}

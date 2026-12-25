// Package sitescout finds how to build a web project from its files: the
// folder it is in, its framework, the install and build commands, the folder
// the static site lands in, the Node version it needs, how to start it and how to
// test it. Nothing is executed.
//
// The detection is the Rust crate of the same name, embedded as WebAssembly
// and run in the process by wazero: no cgo, no program to install.
package sitescout

import (
	"errors"
	"io"
	"io/fs"
	"os"
	"path"
	"strings"
)

// ErrNoSite is returned when nothing looks like a site.
var ErrNoSite = errors.New("sitescout: no site found")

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
	if err := call("detect", files, paths, options, &site); err != nil {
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
	err := call("detect_all", files, paths, options, &sites)
	return sites, err
}

// FilesToRead returns the files [Detect] needs the contents of, among paths.
func FilesToRead(paths []string, options Options) ([]FileRequest, error) {
	var files []FileRequest
	err := call("files_to_read", nil, paths, options, &files)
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

// read lists every path, and reads the files that matter.
func read(fsys fs.FS, options Options) (map[string]string, []string, error) {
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
			switch path.Base(p) {
			case "node_modules", ".git", ".venv", "venv", "target", ".next", ".cache":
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
	if err != nil {
		return nil, nil, err
	}
	wanted, err := FilesToRead(paths, options)
	if err != nil {
		return nil, nil, err
	}
	files := make(map[string]string, len(wanted))
	for _, w := range wanted {
		if contents, err := start(fsys, w); err == nil {
			files[w.Path] = contents
		}
	}
	return files, paths, nil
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

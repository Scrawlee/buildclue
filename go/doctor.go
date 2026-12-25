package buildclue

import (
	"context"
	"errors"
	"net"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"slices"
	"strconv"
	"strings"
	"sync"
	"time"
)

// Needs is what to look at on a machine, before [Diagnose]. Paths are relative
// to the top of the project.
type Needs struct {
	// RootDir is the folder of the project the commands run in.
	RootDir  string           `json:"rootDir"`
	Commands []VersionCommand `json:"commands"`
	// Paths are files and folders that may exist.
	Paths []string `json:"paths"`
	// EnvFiles hold the values of the environment variables.
	EnvFiles []string `json:"envFiles"`
	// Ports of the machine to try.
	Ports []int `json:"ports"`
}

// A VersionCommand prints its version.
type VersionCommand struct {
	// Name is the key in Machine.Versions. When two commands have the same,
	// the first that exists counts.
	Name    string   `json:"name"`
	Program string   `json:"program"`
	Args    []string `json:"args"`
	// InProject commands run in Needs.RootDir, where version managers read
	// which one the project wants. The others run anywhere else: there, they
	// would download the version of the project, or run a file of it.
	InProject bool `json:"inProject"`
}

// A Machine is what was found on it.
type Machine struct {
	// Versions holds what each command printed, by name: empty when it
	// failed, absent when it does not exist.
	Versions map[string]string `json:"versions,omitempty"`
	// Paths are those of Needs.Paths that exist.
	Paths []string `json:"paths,omitempty"`
	// EnvFiles holds the contents of Needs.EnvFiles. No value is in the answer.
	EnvFiles map[string]string `json:"envFiles,omitempty"`
	// Variables are the names of the environment variables that are set.
	Variables []string `json:"variables,omitempty"`
	// Ports are those of Needs.Ports where something answers.
	Ports []int `json:"ports,omitempty"`
}

// A FindingCode says what a [Finding] is about.
type FindingCode string

const (
	// ToolMissing: a tool is not installed.
	ToolMissing FindingCode = "tool_missing"
	// ToolBroken: a tool is there, but does not start.
	ToolBroken FindingCode = "tool_broken"
	// WrongVersion: the project, or one of its dependencies, refuses this version.
	WrongVersion FindingCode = "wrong_version"
	// NotInstalled: the dependencies are not installed.
	NotInstalled FindingCode = "not_installed"
	// EnvMissing: environment variables have no value.
	EnvMissing FindingCode = "env_missing"
	// ServiceDown: a database, an API... does not answer.
	ServiceDown FindingCode = "service_down"
	// PortBusy: something else already uses the port of the development server.
	PortBusy FindingCode = "port_busy"
)

// A Finding is a difference between a machine and what the project needs.
type Finding struct {
	Code FindingCode `json:"code"`
	// Severity is [SeverityError] when the project cannot run here.
	Severity Severity `json:"severity"`
	// Message is in English, for the person who works on the project.
	Message string `json:"message"`
	Fix     *Fix   `json:"fix"`
	// Names are the tools, variables, services or ports it is about.
	Names []string `json:"names"`
}

// NeedsOf returns what to look at on a machine for a project, or [ErrNoSite].
func NeedsOf(files map[string]string, paths []string, options Options) (*Needs, error) {
	var needs *Needs
	if err := call("needs", files, paths, options.given(), &needs); err != nil {
		return nil, err
	}
	if needs == nil {
		return nil, ErrNoSite
	}
	return needs, nil
}

// Diagnose returns what keeps a project from running on a machine, errors
// first, or [ErrNoSite].
func Diagnose(files map[string]string, paths []string, machine Machine, options Options) ([]Finding, error) {
	input := map[string]any{"options": options.given(), "machine": machine}
	if files != nil {
		input["files"] = files
	}
	if paths != nil {
		input["paths"] = paths
	}
	var findings []Finding
	if err := callWith("diagnose", input, &findings); err != nil {
		return nil, err
	}
	if findings == nil {
		return nil, ErrNoSite
	}
	return findings, nil
}

// DiagnoseDir is [Diagnose] for a folder of the disk and this machine. Of all
// commands, only those that print the version of a tool are run.
func DiagnoseDir(ctx context.Context, dir string, options Options) ([]Finding, error) {
	files, paths, err := read(os.DirFS(dir), options)
	if err != nil {
		return nil, err
	}
	needs, err := NeedsOf(files, paths, options)
	if err != nil {
		return nil, err
	}
	return Diagnose(files, paths, inspect(ctx, dir, needs), options)
}

func inspect(ctx context.Context, dir string, needs *Needs) Machine {
	machine := Machine{Versions: map[string]string{}, EnvFiles: map[string]string{}}
	outputs := make([]*string, len(needs.Commands))
	open := make([]bool, len(needs.Ports))
	var group sync.WaitGroup
	for i, command := range needs.Commands {
		group.Go(func() { outputs[i] = version(ctx, command, filepath.Join(dir, needs.RootDir)) })
	}
	for i, port := range needs.Ports {
		group.Go(func() { open[i] = answers(ctx, port) })
	}
	group.Wait()
	for i, command := range needs.Commands {
		if _, known := machine.Versions[command.Name]; !known && outputs[i] != nil {
			machine.Versions[command.Name] = *outputs[i]
		}
	}
	for i, port := range needs.Ports {
		if open[i] {
			machine.Ports = append(machine.Ports, port)
		}
	}
	for _, path := range needs.Paths {
		if _, err := os.Stat(filepath.Join(dir, path)); err == nil {
			machine.Paths = append(machine.Paths, path)
		}
	}
	for _, path := range needs.EnvFiles {
		if text, err := os.ReadFile(filepath.Join(dir, path)); err == nil {
			machine.EnvFiles[path] = strings.ToValidUTF8(string(text), "\uFFFD")
		}
	}
	for _, variable := range os.Environ() {
		if name, value, _ := strings.Cut(variable, "="); name != "" && value != "" {
			machine.Variables = append(machine.Variables, name)
		}
	}
	return machine
}

// version returns what a command prints, or nothing when it fails; nil when it
// does not exist.
func version(ctx context.Context, command VersionCommand, root string) *string {
	ctx, cancel := context.WithTimeout(ctx, 10*time.Second)
	defer cancel()
	// Go never runs a program found in the current folder.
	run := exec.CommandContext(ctx, command.Program, command.Args...)
	run.Dir = os.TempDir()
	if command.InProject && runtime.GOOS != "windows" {
		run.Dir = root
	}
	output, err := run.Output()
	if errors.Is(err, exec.ErrNotFound) {
		return nil
	}
	text := ""
	if err == nil {
		text = strings.ToValidUTF8(string(output[:min(len(output), 4096)]), "\uFFFD")
	}
	return &text
}

// answers tells whether something listens on a port of this machine.
func answers(ctx context.Context, port int) bool {
	dialer := net.Dialer{Timeout: 500 * time.Millisecond}
	return slices.ContainsFunc([]string{"127.0.0.1", "::1"}, func(host string) bool {
		conn, err := dialer.DialContext(ctx, "tcp", net.JoinHostPort(host, strconv.Itoa(port)))
		if err != nil {
			return false
		}
		conn.Close()
		return true
	})
}

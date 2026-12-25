package buildclue

import (
	"io/fs"
	"os"
)

// A ProblemCode says what a [Problem] is about.
type ProblemCode string

const (
	// NoIndexPage: there is no index.html at the top.
	NoIndexPage ProblemCode = "no_index"
	// WrongBasePath: the pages look for their files under another path than the site's.
	WrongBasePath ProblemCode = "wrong_base_path"
	// MissingFile: a script, a style, an image... that a page uses is not there.
	MissingFile ProblemCode = "missing_file"
	// WrongCase: the file is there with other capital letters, which count on a web server.
	WrongCase ProblemCode = "wrong_case"
	// BrokenLink: a link to a page that is not there.
	BrokenLink ProblemCode = "broken_link"
	// LocalAddress: the site calls the machine it was built on.
	LocalAddress ProblemCode = "local_address"
	// InsecureFile: an https page cannot use a file in http.
	InsecureFile ProblemCode = "insecure_file"
	// PublishedSecret: a key or a password that everyone can read.
	PublishedSecret ProblemCode = "published_secret"
	// PrivateFile: a file that is never meant to be public, such as .env.
	PrivateFile ProblemCode = "private_file"
)

// Severity is how bad a [Problem] is.
type Severity string

const (
	// SeverityError: visitors see something broken, or something that should be private.
	SeverityError Severity = "error"
	// SeverityWarning: it may be meant.
	SeverityWarning Severity = "warning"
)

// A Problem is something wrong with a site that is about to be published.
type Problem struct {
	Code     ProblemCode `json:"code"`
	Severity Severity    `json:"severity"`
	// Message is in English, for the person who owns the project.
	Message string `json:"message"`
	// File is where it is, the first time. It may be empty, and Line 0.
	File string `json:"file"`
	Line int    `json:"line"`
	// Target is the address that is wrong, or the start of the secret.
	Target string `json:"target"`
	// Files is how many files have it.
	Files int `json:"files"`
}

// CheckOptions say how the site will be served.
type CheckOptions struct {
	// BasePath is the path it will be under ("/docs/"), when it is not the
	// top of a domain.
	BasePath string
}

// Check returns what is wrong with a built site, errors first. files holds
// contents by path; paths are every other path: a file that is not known is a
// missing one.
func Check(files map[string]string, paths []string, options CheckOptions) ([]Problem, error) {
	given := map[string]any{}
	if options.BasePath != "" {
		given["basePath"] = options.BasePath
	}
	var problems []Problem
	err := call("check", files, paths, given, &problems)
	return problems, err
}

// FilesToCheck returns the files [Check] needs the contents of, among paths.
func FilesToCheck(paths []string) ([]FileRequest, error) {
	var files []FileRequest
	err := call("files_to_check", nil, paths, map[string]any{}, &files)
	return files, err
}

// CheckFS is [Check] for a file system.
func CheckFS(fsys fs.FS, options CheckOptions) ([]Problem, error) {
	// Everything counts: what is in a built folder is published.
	paths, err := list(fsys, nil)
	if err != nil {
		return nil, err
	}
	wanted, err := FilesToCheck(paths)
	if err != nil {
		return nil, err
	}
	return Check(contents(fsys, wanted), paths, options)
}

// CheckDir is [Check] for a folder of the disk.
func CheckDir(dir string, options CheckOptions) ([]Problem, error) {
	return CheckFS(os.DirFS(dir), options)
}

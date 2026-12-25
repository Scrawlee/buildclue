package sitescout

import "strings"

// A CauseCode says what a [Cause] is about.
type CauseCode string

const (
	CauseOutOfMemory CauseCode = "out_of_memory"
	CauseDiskFull    CauseCode = "disk_full"
	// CauseLockfileOutdated: the lockfile and `package.json` do not say the same.
	CauseLockfileOutdated CauseCode = "lockfile_outdated"
	CauseLockfileMissing  CauseCode = "lockfile_missing"
	// CauseWrongPackageManager: another package manager than the project's, or another version of it.
	CauseWrongPackageManager CauseCode = "wrong_package_manager"
	// CauseDependencyConflict: two packages want different versions of a third one.
	CauseDependencyConflict CauseCode = "dependency_conflict"
	CausePackageNotFound    CauseCode = "package_not_found"
	CauseVersionNotFound    CauseCode = "version_not_found"
	// CauseAccessDenied: the registry or the Git host refuses: a token is missing.
	CauseAccessDenied CauseCode = "access_denied"
	// CauseWrongVersion: the project or a package refuses this version of Node, Ruby...
	CauseWrongVersion CauseCode = "wrong_version"
	// CauseOldOpenssl: code for an old OpenSSL, which Node 17 and later do not have.
	CauseOldOpenssl CauseCode = "old_openssl"
	// CausePlatformPackageMissing: the part of a package made for this system was not installed.
	CausePlatformPackageMissing CauseCode = "platform_package_missing"
	// CauseNativeBuildFailed: A package has to be compiled here, and could not be.
	CauseNativeBuildFailed CauseCode = "native_build_failed"
	// CauseProjectFileMissing: no `package.json`, no `requirements.txt`...: often the wrong folder.
	CauseProjectFileMissing CauseCode = "project_file_missing"
	CauseMissingScript      CauseCode = "missing_script"
	CauseCommandNotFound    CauseCode = "command_not_found"
	// CauseMissingPackage: A package is used, but is not in the dependencies.
	CauseMissingPackage CauseCode = "missing_package"
	// CauseMissingImport: A file of the project imports another one that is not there.
	CauseMissingImport      CauseCode = "missing_import"
	CauseMissingExport      CauseCode = "missing_export"
	CauseMissingEnvVariable CauseCode = "missing_env_variable"
	// CauseModuleFormat: `import` where `require` is expected, or the reverse.
	CauseModuleFormat CauseCode = "module_format"
	CauseTypeError    CauseCode = "type_error"
	CauseLintError    CauseCode = "lint_error"
	CauseSyntaxError  CauseCode = "syntax_error"
	// CauseWarningsAsErrors: `CI=true` makes errors of the warnings.
	CauseWarningsAsErrors CauseCode = "warnings_as_errors"
	// CauseBrowserOnly: `window`, `document`...: they do not exist while the site is built.
	CauseBrowserOnly CauseCode = "browser_only"
	// CauseBrokenLink: the framework found links that go nowhere, and stops.
	CauseBrokenLink CauseCode = "broken_link"
	// CauseNotStatic: A page cannot be made before someone asks for it.
	CauseNotStatic    CauseCode = "not_static"
	CauseThemeMissing CauseCode = "theme_missing"
	CauseHugoExtended CauseCode = "hugo_extended"
	// CauseConfigError: A setting of the site generator is wrong.
	CauseConfigError CauseCode = "config_error"
	// CauseNetwork: A server did not answer.
	CauseNetwork          CauseCode = "network"
	CausePermissionDenied CauseCode = "permission_denied"
	// CausePageError: the code of a page failed.
	CausePageError CauseCode = "page_error"
	// CauseUnknown: the first error of the output, when it is not a known one.
	CauseUnknown CauseCode = "unknown"
)

// A Cause is why a build failed.
type Cause struct {
	Code CauseCode `json:"code"`
	// Message is in English, for the person who owns the project.
	Message string `json:"message"`
	Fix     *Fix   `json:"fix"`
	// File is the file of the project to look at, and Line the line in it.
	// It may be empty, and Line 0.
	File string `json:"file"`
	Line int    `json:"line"`
	// Excerpt is the line of the output that says it, keys and passwords hidden.
	Excerpt string `json:"excerpt"`
	// LogLine is where that line is, from 1.
	LogLine int `json:"logLine"`
}

// Explain returns why a build failed, from its output, the most likely cause
// first. There is none when nothing looks like an error.
func Explain(output string) ([]Cause, error) {
	var causes []Cause
	input := map[string]any{"output": strings.ToValidUTF8(output, "\uFFFD")}
	err := callWith("explain", input, &causes)
	return causes, err
}

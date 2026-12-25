"""Finds how to build a web project from its files. Nothing is executed.

>>> import sitescout
>>> site = sitescout.detect({"index.html": "<h1>Hello</h1>"})
>>> site.framework.id
'static'
"""

from __future__ import annotations

import json
import os
from collections.abc import Callable, Iterable, Mapping
from dataclasses import dataclass, field
from typing import Any, Literal

from . import _core

__all__ = [
    "Cause",
    "CauseCode",
    "Detection",
    "Dev",
    "EnvVariable",
    "FileRequest",
    "Finding",
    "FindingCode",
    "Fix",
    "Framework",
    "HeaderRule",
    "Machine",
    "Needs",
    "PackageManager",
    "Problem",
    "ProblemCode",
    "Redirect",
    "Service",
    "TestSuite",
    "Tool",
    "VersionCommand",
    "Warning",
    "WarningCode",
    "check",
    "check_directory",
    "detect",
    "detect_all",
    "detect_all_in_directory",
    "detect_directory",
    "diagnose",
    "diagnose_directory",
    "explain",
    "files_to_check",
    "files_to_read",
    "needs",
]

Tool = Literal[
    "node", "bun", "deno", "python", "ruby", "go", "rust", "hugo", "zola", "quarto", "flutter", "dotnet"
]

WarningCode = Literal[
    "needs_static_config",
    "no_index",
    "output_unclear",
    "build_unclear",
    "export_first",
    "node_pin_ignored",
    "node_unavailable",
    "tool_unavailable",
    "rule_ignored",
]


FindingCode = Literal[
    "tool_missing",
    "tool_broken",
    "wrong_version",
    "not_installed",
    "env_missing",
    "service_down",
    "port_busy",
]

CauseCode = Literal[
    "out_of_memory",
    "disk_full",
    "lockfile_outdated",
    "lockfile_missing",
    "wrong_package_manager",
    "dependency_conflict",
    "package_not_found",
    "version_not_found",
    "access_denied",
    "wrong_version",
    "old_openssl",
    "platform_package_missing",
    "native_build_failed",
    "project_file_missing",
    "missing_script",
    "command_not_found",
    "missing_package",
    "missing_import",
    "missing_export",
    "missing_env_variable",
    "module_format",
    "type_error",
    "lint_error",
    "syntax_error",
    "warnings_as_errors",
    "browser_only",
    "broken_link",
    "not_static",
    "theme_missing",
    "hugo_extended",
    "config_error",
    "network",
    "permission_denied",
    "page_error",
    "unknown",
]

ProblemCode = Literal[
    "no_index",
    "wrong_base_path",
    "missing_file",
    "wrong_case",
    "broken_link",
    "local_address",
    "insecure_file",
    "published_secret",
    "private_file",
]


@dataclass(frozen=True)
class Framework:
    id: str
    """Stable, for code: ``vite``, ``sveltekit``, ``hugo``, ``static``..."""
    name: str
    """For people: ``Vite``, ``SvelteKit``..."""


@dataclass(frozen=True)
class PackageManager:
    name: Literal["npm", "pnpm", "yarn", "bun"]
    version: str | None


@dataclass(frozen=True)
class Dev:
    command: str
    """Starts the development server, from ``root_dir``, once installed."""
    url: str | None
    """Where it answers. ``None``: could not be told."""


@dataclass(frozen=True)
class TestSuite:
    __test__ = False  # Not a test of pytest.

    id: str
    """Stable, for code: ``vitest``, ``playwright``..."""
    name: str
    """For people: ``Vitest``, ``Playwright``..."""
    kind: Literal["unit", "end-to-end"]
    """``end-to-end``: in a browser, on the whole site."""
    command: str
    """Runs every test once, from ``root_dir``, once installed."""
    setup_command: str | None
    """To run once before, such as the download of Playwright's browsers."""


@dataclass(frozen=True)
class EnvVariable:
    name: str
    has_example: bool
    """Without an example value, it has to be filled in."""
    file: str
    """The example file."""


@dataclass(frozen=True)
class Service:
    """A database, an API... that the project expects to find running."""

    name: str
    image: str | None
    """The Docker image, such as ``postgres:18``. ``None``: built by the project."""
    port: int | None
    """The port on the machine, when it has one that is known."""
    command: str
    """Starts it, from ``root_dir``."""
    file: str
    """The Docker Compose file."""


@dataclass(frozen=True)
class Redirect:
    """Another answer for some addresses."""

    from_: str
    """``/old/*``, ``/blog/:slug``: ``*`` is the whole end of the address,
    ``:name`` one part of it. (``from`` is a word of Python.)"""
    to: str
    """``/new/:splat``, where ``:splat`` is what ``*`` was, or another site."""
    status: int
    """200 shows ``to`` without changing the address (a rewrite), 3xx sends there."""
    force: bool
    """Even where the site has a file. Otherwise, the file wins."""


@dataclass(frozen=True)
class HeaderRule:
    """Headers of the answers for some addresses."""

    path: str
    """``/assets/*``, ``/*.js``: ``*`` is any text, ``/`` included."""
    values: Mapping[str, str] = field(hash=False)


@dataclass(frozen=True)
class Fix:
    """What to change in a project to solve a warning."""

    command: str | None
    """A command to run first."""
    file: str | None
    """The file to change, which may not exist yet."""
    code: str | None
    """What to have in that file: the setting, not the whole file."""


@dataclass(frozen=True)
class Warning:
    code: WarningCode
    message: str
    """In English, for the person who owns the project."""
    fix: Fix | None = None
    """What to change in the project to solve it."""


@dataclass(frozen=True)
class VersionCommand:
    """A command that prints its version."""

    name: str
    """The key in :attr:`Machine.versions`. When two commands have the same, the first that exists counts."""
    program: str
    args: tuple[str, ...]
    in_project: bool
    """To run in :attr:`Needs.root_dir`, where version managers read which one the
    project wants. The others run anywhere else: there, they would download the
    version of the project, or run a file of it."""


@dataclass(frozen=True)
class Needs:
    """What to look at on a machine. Paths are relative to the top of the project."""

    root_dir: str
    """The folder of the project the commands run in."""
    commands: tuple[VersionCommand, ...]
    paths: tuple[str, ...]
    """Files and folders that may exist."""
    env_files: tuple[str, ...]
    """Files with the values of the environment variables."""
    ports: tuple[int, ...]
    """Ports of the machine to try."""


@dataclass(frozen=True)
class Machine:
    """What was found on a machine."""

    versions: Mapping[str, str] = field(default_factory=dict)
    """What each command printed, by name. Empty when it failed, absent when it does not exist."""
    paths: Iterable[str] = ()
    """Those of :attr:`Needs.paths` that exist."""
    env_files: Mapping[str, str] = field(default_factory=dict, repr=False)
    """The contents of :attr:`Needs.env_files`. No value is in the answer."""
    variables: Iterable[str] = ()
    """Names of the environment variables that are set."""
    ports: Iterable[int] = ()
    """Those of :attr:`Needs.ports` where something answers."""


@dataclass(frozen=True)
class Finding:
    """A difference between a machine and what the project needs."""

    code: FindingCode
    severity: Literal["error", "warning"]
    """``error``: the project cannot run here."""
    message: str
    """In English, for the person who works on the project."""
    fix: Fix | None
    names: tuple[str, ...]
    """The tools, variables, services or ports it is about."""


@dataclass(frozen=True)
class Cause:
    """Why a build failed."""

    code: CauseCode
    message: str
    """In English, for the person who owns the project."""
    fix: Fix | None
    file: str | None
    """The file of the project to look at."""
    line: int | None
    excerpt: str
    """The line of the output that says it, keys and passwords hidden."""
    log_line: int
    """Where that line is, from 1."""


@dataclass(frozen=True)
class Problem:
    """Something wrong with a site that is about to be published."""

    code: ProblemCode
    severity: Literal["error", "warning"]
    """``error``: visitors see something broken or private. ``warning``: it may be meant."""
    message: str
    """In English, for the person who owns the project."""
    file: str | None
    """Where it is, the first time."""
    line: int | None
    target: str | None
    """The address that is wrong, or the start of the secret."""
    files: int
    """How many files have it."""


@dataclass(frozen=True)
class FileRequest:
    path: str
    max_bytes: int
    """Reading only the first bytes is fine for a longer file."""


@dataclass(frozen=True)
class Detection:
    """How to build one project."""

    framework: Framework
    project_dir: str
    """Folder of the project's own files (``""``: the top)."""
    root_dir: str
    """Folder to run the commands in: ``project_dir``, or the workspace root above it."""
    install_command: str | None
    build_command: str | None
    output_dir: str | None
    """Where the static site lands, relative to ``root_dir``. ``None`` with a
    build command: could not be told. Without one: the files are the site."""
    base_path: str | None
    """The site expects to be served under this path (``/docs/``)."""
    package_manager: PackageManager | None
    node_version: int | None
    """Node major to use, among ``node_versions``."""
    tools: tuple[Tool, ...]
    """What the commands need installed."""
    hosting_file: str | None
    """The hosting file (``netlify.toml``...) some values come from."""
    confidence: Literal["low", "medium", "high"]
    warnings: tuple[Warning, ...]
    dev: Dev | None = None
    """How to work on it, or try it, on one's own machine."""
    tests: tuple[TestSuite, ...] = ()
    env: tuple[EnvVariable, ...] = ()
    """The environment variables its example file lists. Values are never given."""
    services: tuple[Service, ...] = ()
    """What runs beside it, from the project's Docker Compose file."""
    redirects: tuple[Redirect, ...] = ()
    """Redirects and rewrites, in one syntax whatever the host. The first that
    fits an address wins."""
    headers: tuple[HeaderRule, ...] = ()
    """Headers to add to the answers, in the same syntax."""
    sources: Mapping[str, str] = field(default_factory=dict, hash=False)
    """The file each value was read in, by its name here: ``output_dir``,
    ``build_command``... A value that is not listed is the usual one of the
    framework."""


def detect(
    files: Mapping[str, str],
    *,
    paths: Iterable[str] = (),
    root: str | None = None,
    node_versions: Iterable[int] | None = None,
    tools: Iterable[Tool] | None = None,
) -> Detection | None:
    """The site of a project, or ``None`` when nothing looks like one.

    ``files`` holds contents by path, ``paths`` every other path known.
    ``root`` looks at one folder only. ``node_versions`` (the preferred ones
    first) and ``tools`` say what the build machine has.
    """
    site = _call(_core.detect, files, paths, root, node_versions, tools)
    return None if site is None else _detection(site)


def detect_all(
    files: Mapping[str, str],
    *,
    paths: Iterable[str] = (),
    root: str | None = None,
    node_versions: Iterable[int] | None = None,
    tools: Iterable[Tool] | None = None,
) -> list[Detection]:
    """Every site of a repository, the most likely first. See :func:`detect`."""
    sites = _call(_core.detect_all, files, paths, root, node_versions, tools)
    return [_detection(site) for site in sites]


def files_to_read(paths: Iterable[str], *, root: str | None = None) -> list[FileRequest]:
    """Which files :func:`detect` needs the contents of."""
    wanted = _call(_core.files_to_read, {}, paths, root, None, None)
    return [FileRequest(path=f["path"], max_bytes=f["maxBytes"]) for f in wanted]


def detect_directory(
    folder: str | os.PathLike[str],
    *,
    root: str | None = None,
    node_versions: Iterable[int] | None = None,
    tools: Iterable[Tool] | None = None,
) -> Detection | None:
    """The site of a folder of the disk. See :func:`detect`."""
    files, paths = _project(folder, root)
    return detect(files, paths=paths, root=root, node_versions=node_versions, tools=tools)


def detect_all_in_directory(
    folder: str | os.PathLike[str],
    *,
    root: str | None = None,
    node_versions: Iterable[int] | None = None,
    tools: Iterable[Tool] | None = None,
) -> list[Detection]:
    """Every site of a folder of the disk, the most likely first. See :func:`detect`."""
    files, paths = _project(folder, root)
    return detect_all(files, paths=paths, root=root, node_versions=node_versions, tools=tools)


def check(
    files: Mapping[str, str], *, paths: Iterable[str] = (), base_path: str | None = None
) -> list[Problem]:
    """What is wrong with a built site, errors first.

    ``files`` holds contents by path, ``paths`` every other path: a file that
    is not known is a missing one. ``base_path`` is the path the site will be
    served under (``/docs/``), when it is not the top of a domain.
    """
    options = {} if base_path is None else {"basePath": base_path}
    found = _answer(_core.check, {"files": dict(files), "paths": list(paths), "options": options})
    return [Problem(**p) for p in found]


def files_to_check(paths: Iterable[str]) -> list[FileRequest]:
    """Which files :func:`check` needs the contents of."""
    wanted = _answer(_core.files_to_check, {"paths": list(paths)})
    return [FileRequest(path=f["path"], max_bytes=f["maxBytes"]) for f in wanted]


def check_directory(folder: str | os.PathLike[str], *, base_path: str | None = None) -> list[Problem]:
    """What is wrong with the folder a build made. See :func:`check`."""
    # Everything counts: what is in a built folder is published.
    paths = _list(folder, frozenset())
    return check(_read(folder, files_to_check(paths)), paths=paths, base_path=base_path)


def _call(
    function: Callable[[str], str],
    files: Mapping[str, str],
    paths: Iterable[str],
    root: str | None,
    node_versions: Iterable[int] | None,
    tools: Iterable[Tool] | None,
) -> Any:
    options: dict[str, Any] = {}
    if root is not None:
        options["root"] = root
    if node_versions is not None:
        options["nodeVersions"] = list(node_versions)
    if tools is not None:
        options["tools"] = list(tools)
    return _answer(function, {"files": dict(files), "paths": list(paths), "options": options})


def needs(
    files: Mapping[str, str], *, paths: Iterable[str] = (), root: str | None = None
) -> Needs | None:
    """What to look at on a machine before :func:`diagnose`. ``None``: nothing looks like a site."""
    given = {"files": dict(files), "paths": list(paths), "options": {} if root is None else {"root": root}}
    found = _answer(_core.needs, given)
    if found is None:
        return None
    return Needs(
        root_dir=found["rootDir"],
        commands=tuple(
            VersionCommand(c["name"], c["program"], tuple(c["args"]), c["inProject"]) for c in found["commands"]
        ),
        paths=tuple(found["paths"]),
        env_files=tuple(found["envFiles"]),
        ports=tuple(found["ports"]),
    )


def diagnose(
    files: Mapping[str, str], machine: Machine, *, paths: Iterable[str] = (), root: str | None = None
) -> list[Finding] | None:
    """What keeps a project from running on a machine, errors first."""
    given = {
        "files": dict(files),
        "paths": list(paths),
        "options": {} if root is None else {"root": root},
        "machine": {
            "versions": dict(machine.versions),
            "paths": list(machine.paths),
            "envFiles": dict(machine.env_files),
            "variables": list(machine.variables),
            "ports": list(machine.ports),
        },
    }
    found = _answer(_core.diagnose, given)
    if found is None:
        return None
    return [
        Finding(
            code=f["code"],
            severity=f["severity"],
            message=f["message"],
            fix=None if f["fix"] is None else Fix(**f["fix"]),
            names=tuple(f["names"]),
        )
        for f in found
    ]


def diagnose_directory(folder: str | os.PathLike[str], *, root: str | None = None) -> list[Finding] | None:
    """What keeps the project of a folder from running on this machine.

    Of all commands, only those that print the version of a tool are run.
    """
    from ._machine import inspect

    files, paths = _project(folder, root)
    needed = needs(files, paths=paths, root=root)
    if needed is None:
        return None
    return diagnose(files, inspect(folder, needed), paths=paths, root=root)


def explain(output: str) -> list[Cause]:
    """Why a build failed, from its output: the most likely cause first.

    The list is empty when nothing looks like an error.
    """
    return [
        Cause(
            code=c["code"],
            message=c["message"],
            fix=None if c["fix"] is None else Fix(**c["fix"]),
            file=c["file"],
            line=c["line"],
            excerpt=c["excerpt"],
            log_line=c["logLine"],
        )
        for c in _answer(_core.explain, {"output": output})
    ]


def _answer(function: Callable[[str], str], given: dict[str, Any]) -> Any:
    answer = json.loads(function(json.dumps(given)))
    if "error" in answer:
        raise ValueError(answer["error"])
    return answer["ok"]


def _detection(site: dict[str, Any]) -> Detection:
    manager = site["packageManager"]
    return Detection(
        framework=Framework(**site["framework"]),
        project_dir=site["projectDir"],
        root_dir=site["rootDir"],
        install_command=site["installCommand"],
        build_command=site["buildCommand"],
        output_dir=site["outputDir"],
        base_path=site["basePath"],
        package_manager=None if manager is None else PackageManager(**manager),
        node_version=site["nodeVersion"],
        tools=tuple(site["tools"]),
        hosting_file=site["hostingFile"],
        confidence=site["confidence"],
        warnings=tuple(
            Warning(w["code"], w["message"], None if w["fix"] is None else Fix(**w["fix"]))
            for w in site["warnings"]
        ),
        dev=None if site["dev"] is None else Dev(**site["dev"]),
        tests=tuple(
            TestSuite(t["id"], t["name"], t["kind"], t["command"], t["setupCommand"]) for t in site["tests"]
        ),
        env=tuple(EnvVariable(v["name"], v["hasExample"], v["file"]) for v in site["env"]),
        services=tuple(Service(**s) for s in site["services"]),
        redirects=tuple(Redirect(r["from"], r["to"], r["status"], r["force"]) for r in site["redirects"]),
        headers=tuple(HeaderRule(**h) for h in site["headers"]),
        sources={_snake(name): file for name, file in site["sources"].items()},
    )


def _snake(name: str) -> str:
    return "".join(f"_{c.lower()}" if c.isupper() else c for c in name)


_SKIPPED = frozenset({"node_modules", ".git", ".venv", "venv", "target", ".next", ".cache"})
_MAX_PATHS = 100_000


def _project(folder: str | os.PathLike[str], root: str | None) -> tuple[dict[str, str], list[str]]:
    """Every path of a project, and the contents of the files that matter."""
    paths = _list(folder, _SKIPPED)
    return _read(folder, files_to_read(paths, root=root)), paths


def _list(folder: str | os.PathLike[str], skipped: frozenset[str]) -> list[str]:
    top = os.fspath(folder)
    os.listdir(top)  # The top must be readable, a folder inside may not be.
    paths: list[str] = []
    for parent, folders, names in os.walk(top):
        folders[:] = [f for f in folders if f not in skipped]
        for name in names:
            path = os.path.join(parent, name)
            if not os.path.islink(path):
                paths.append(os.path.relpath(path, top).replace(os.sep, "/"))
        if len(paths) > _MAX_PATHS:
            break
    # A name that is not text cannot be a file that matters.
    return [p for p in paths if p.isprintable()]


def _read(folder: str | os.PathLike[str], requests: list[FileRequest]) -> dict[str, str]:
    top = os.fspath(folder)
    files: dict[str, str] = {}
    for wanted in requests:
        try:
            with open(os.path.join(top, wanted.path), "rb") as file:
                files[wanted.path] = file.read(wanted.max_bytes).decode("utf-8", "replace")
        except OSError:
            continue
    return files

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
    "Detection",
    "Dev",
    "EnvVariable",
    "FileRequest",
    "Fix",
    "Framework",
    "PackageManager",
    "TestSuite",
    "Tool",
    "Warning",
    "WarningCode",
    "detect",
    "detect_all",
    "detect_all_in_directory",
    "detect_directory",
    "files_to_read",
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
    files, paths = _read(folder, root)
    return detect(files, paths=paths, root=root, node_versions=node_versions, tools=tools)


def detect_all_in_directory(
    folder: str | os.PathLike[str],
    *,
    root: str | None = None,
    node_versions: Iterable[int] | None = None,
    tools: Iterable[Tool] | None = None,
) -> list[Detection]:
    """Every site of a folder of the disk, the most likely first. See :func:`detect`."""
    files, paths = _read(folder, root)
    return detect_all(files, paths=paths, root=root, node_versions=node_versions, tools=tools)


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
    given = {"files": dict(files), "paths": list(paths), "options": options}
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
        sources={_snake(name): file for name, file in site["sources"].items()},
    )


def _snake(name: str) -> str:
    return "".join(f"_{c.lower()}" if c.isupper() else c for c in name)


_SKIPPED = {"node_modules", ".git", ".venv", "venv", "target", ".next", ".cache"}
_MAX_PATHS = 100_000


def _read(folder: str | os.PathLike[str], root: str | None) -> tuple[dict[str, str], list[str]]:
    """Every path of a folder, and the contents of the files that matter."""
    top = os.fspath(folder)
    os.listdir(top)  # The top must be readable, a folder inside may not be.
    paths: list[str] = []
    for parent, folders, names in os.walk(top):
        folders[:] = [f for f in folders if f not in _SKIPPED]
        for name in names:
            path = os.path.join(parent, name)
            if not os.path.islink(path):
                paths.append(os.path.relpath(path, top).replace(os.sep, "/"))
        if len(paths) > _MAX_PATHS:
            break
    # A name that is not text cannot be a file that matters.
    paths = [p for p in paths if p.isprintable()]
    files: dict[str, str] = {}
    for wanted in files_to_read(paths, root=root):
        try:
            with open(os.path.join(top, wanted.path), "rb") as file:
                files[wanted.path] = file.read(wanted.max_bytes).decode("utf-8", "replace")
        except OSError:
            continue
    return files, paths

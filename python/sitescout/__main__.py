"""The ``sitescout`` command."""

from __future__ import annotations

import argparse
import json
import os
import sys
from collections.abc import Sized
from dataclasses import asdict
from importlib.metadata import version
from pathlib import Path

from . import Cause, Detection, Finding, check_directory, detect_all_in_directory, detect_directory, diagnose_directory, explain


def main() -> int:
    if sys.argv[1:2] == ["check"]:
        return _check(sys.argv[2:])
    if sys.argv[1:2] == ["explain"]:
        return _explain(sys.argv[2:])
    if sys.argv[1:2] == ["doctor"]:
        return _doctor(sys.argv[2:])
    parser = argparse.ArgumentParser(
        prog="sitescout",
        description="Finds how to build a web project. Nothing is executed.",
        epilog="`sitescout check` looks at a built site before it is published (see `sitescout check --help`). "
        "`sitescout explain` says why a build failed, from its output. "
        "`sitescout doctor` compares this machine with what the project needs. "
        "Exits with 1 when no site is found.",
    )
    parser.add_argument("folder", nargs="?", default=".")
    parser.add_argument("--json", action="store_true", help="print JSON (an object, or a list with --all)")
    parser.add_argument("--all", action="store_true", help="every site found, not only the best one")
    parser.add_argument("--root", help="look at this folder of the project only")
    parser.add_argument("--node", type=_majors, help="Node majors available, preferred first (24,26,22)")
    parser.add_argument("-V", "--version", action="version", version=version("sitescout"))
    args = parser.parse_args()
    try:
        found = detect_all_in_directory(args.folder, root=args.root, node_versions=args.node)
    except OSError as error:
        parser.error(str(error))
    if not args.all:
        found = found[:1]
    if args.json:
        sites = [_json(site) for site in found]
        shown = sites if args.all else next(iter(sites), None)
        print(json.dumps(shown, indent=2, ensure_ascii=False))
    else:
        print("\n".join(map(_describe, found)) or "No site found.")
    return 0 if found else 1


def _check(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(
        prog="sitescout check",
        description="Looks at a built site before it is published: missing files, broken links, secrets.",
        epilog="Exits with 1 when there is an error.",
    )
    parser.add_argument("folder", nargs="?", help="default: the output of the project here")
    parser.add_argument("--json", action="store_true", help="print JSON")
    parser.add_argument("--base", help="the path the site will be served under (/docs/)")
    args = parser.parse_args(arguments)
    folder = args.folder
    if folder is None:
        site = detect_directory(".")
        if site is None or site.output_dir is None:
            parser.error("give the folder of the built site")
        folder = os.path.normpath(os.path.join(site.root_dir, site.output_dir))
        if not os.path.isdir(folder):
            parser.error(f"{folder} does not exist: build the site first ({site.build_command})")
    try:
        problems = check_directory(folder, base_path=args.base)
    except OSError as error:
        parser.error(str(error))
    errors = sum(p.severity == "error" for p in problems)
    if args.json:
        print(json.dumps([asdict(p) for p in problems], indent=2, ensure_ascii=False))
        return 1 if errors else 0
    for p in problems:
        print(f"{p.severity:<9}{p.message}")
        if p.file is not None:
            line = "" if p.line is None else f":{p.line}"
            more = f" (and {p.files - 1} more)" if p.files > 1 else ""
            print(f"{'':9}{p.file}{line}{more}")
    warnings = len(problems) - errors
    print(f"{folder}: {_said(errors, 'error')}, {_said(warnings, 'warning')}")
    return 1 if errors else 0


def _explain(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(
        prog="sitescout explain",
        description="Reads the output of a build that failed, and says why.",
        epilog="Exits with 1 when it finds no error.",
    )
    parser.add_argument("file", nargs="?", default="-", help="default: what is piped in")
    parser.add_argument("--json", action="store_true", help="print JSON")
    args = parser.parse_args(arguments)
    try:
        output = sys.stdin.buffer.read() if args.file == "-" else Path(args.file).read_bytes()
    except OSError as error:
        parser.error(str(error))
    causes = explain(output.decode("utf-8", "replace"))
    if args.json:
        print(json.dumps([_json(c) for c in causes], indent=2, ensure_ascii=False))
    elif not causes:
        print("No error found.")
    else:
        for c in causes:
            print(f"{'error':<9}{c.message}")
            if c.file is not None:
                print(f"{'':9}{c.file}{'' if c.line is None else f':{c.line}'}")
            if c.fix and c.fix.command:
                print(f"{'fix':<9}{c.fix.command}")
            print(f"{f'line {c.log_line}':<9}{c.excerpt}")
    return 0 if causes else 1


def _doctor(arguments: list[str]) -> int:
    parser = argparse.ArgumentParser(
        prog="sitescout doctor",
        description="Compares this machine with what the project needs to run: tools and their versions, "
        "dependencies, environment variables, services, ports. It only runs commands that print a version.",
        epilog="Exits with 1 when there is an error.",
    )
    parser.add_argument("folder", nargs="?", default=".")
    parser.add_argument("--json", action="store_true", help="print JSON")
    args = parser.parse_args(arguments)
    try:
        findings = diagnose_directory(args.folder)
    except OSError as error:
        parser.error(str(error))
    if args.json:
        shown = None if findings is None else [_json(f) for f in findings]
        print(json.dumps(shown, indent=2, ensure_ascii=False))
    elif findings is None:
        print("No site found.")
    else:
        for f in findings:
            print(f"{f.severity:<9}{f.message}")
            if f.fix and f.fix.command:
                print(f"{'fix':<9}{f.fix.command}")
        if not findings:
            print("This machine has what the project needs.")
    return 1 if findings is None or any(f.severity == "error" for f in findings) else 0


def _said(count: int, what: str) -> str:
    return f"{count} {what}{'' if count == 1 else 's'}"


def _majors(text: str) -> list[int]:
    return [int(v) for v in text.split(",")]


def _json(answer: Detection | Cause | Finding) -> dict[str, object]:
    """The names every language's command prints."""

    def camel(name: str) -> str:
        first, *rest = name.split("_")
        return first + "".join(word.title() for word in rest)

    def renamed(value: object) -> object:
        if isinstance(value, dict):
            # The names of headers are not ours.
            return {camel(k): v if k == "values" else renamed(v) for k, v in value.items()}
        if isinstance(value, (list, tuple)):
            return [renamed(v) for v in value]
        return value

    return {camel(k): renamed(v) for k, v in asdict(answer).items()}


def _count(*lists: tuple[Sized, str]) -> str | None:
    """Such as ``2 redirects, 1 header rule``."""
    said = [f"{len(found)} {what}{'s' if len(found) > 1 else ''}" for found, what in lists if found]
    return ", ".join(said) or None


def _describe(site: Detection) -> str:
    lines: list[tuple[str, object]] = [
        ("folder", site.root_dir or "."),
        ("install", site.install_command),
        ("build", site.build_command),
        ("output", "." if site.output_dir == "" else site.output_dir),
        ("node", site.node_version),
        ("base", site.base_path),
        ("dev", site.dev and (f"{site.dev.command}  ({site.dev.url})" if site.dev.url else site.dev.command)),
        *(("test", f"{t.command}  ({t.name})") for t in site.tests),
        ("env", ", ".join(v.name for v in site.env if not v.has_example) or None),
        *(("service", s.command + (f"  (port {s.port})" if s.port else "")) for s in site.services),
        ("rules", _count((site.redirects, "redirect"), (site.headers, "header rule"))),
        ("from", site.hosting_file),
    ]
    for warning in site.warnings:
        lines.append(("warning", warning.message))
        if fix := warning.fix:
            lines.append(("fix", fix.command))
            if fix.file and fix.code:
                lines.append(("fix", f"{fix.file}: {fix.code.replace(chr(10), '; ')}"))
    shown = [f"  {label:<9}{value}\n" for label, value in lines if value is not None]
    return f"{site.framework.name}\n{''.join(shown)}"


if __name__ == "__main__":
    sys.exit(main())

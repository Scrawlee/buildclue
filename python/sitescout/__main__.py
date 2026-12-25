"""The ``sitescout`` command."""

from __future__ import annotations

import argparse
import json
import sys
from dataclasses import asdict
from importlib.metadata import version

from . import Detection, detect_all_in_directory


def main() -> int:
    parser = argparse.ArgumentParser(
        prog="sitescout",
        description="Finds how to build a web project. Nothing is executed.",
        epilog="Exits with 1 when no site is found.",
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


def _majors(text: str) -> list[int]:
    return [int(v) for v in text.split(",")]


def _json(site: Detection) -> dict[str, object]:
    """The names every language's command prints."""

    def camel(name: str) -> str:
        first, *rest = name.split("_")
        return first + "".join(word.title() for word in rest)

    def renamed(value: object) -> object:
        if isinstance(value, dict):
            return {camel(k): renamed(v) for k, v in value.items()}
        if isinstance(value, (list, tuple)):
            return [renamed(v) for v in value]
        return value

    return {camel(k): renamed(v) for k, v in asdict(site).items()}


def _describe(site: Detection) -> str:
    lines: list[tuple[str, object]] = [
        ("folder", site.root_dir or "."),
        ("install", site.install_command),
        ("build", site.build_command),
        ("output", "." if site.output_dir == "" else site.output_dir),
        ("node", site.node_version),
        ("base", site.base_path),
        ("from", site.hosting_file),
        ("dev", site.dev and (f"{site.dev.command}  ({site.dev.url})" if site.dev.url else site.dev.command)),
        *(("test", f"{t.command}  ({t.name})") for t in site.tests),
        ("env", ", ".join(v.name for v in site.env if not v.has_example) or None),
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

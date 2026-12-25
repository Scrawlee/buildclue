"""Looks at this machine."""

from __future__ import annotations

import os
import socket
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from . import Machine, Needs, VersionCommand

_COMMAND_TIME = 10
_PORT_TIME = 0.5
_WINDOWS = sys.platform == "win32"


def inspect(folder: str | os.PathLike[str], needs: Needs) -> Machine:
    """Of all commands, only those that print the version of a tool are run."""
    top = Path(folder)
    versions: dict[str, str] = {}
    env_files: dict[str, str] = {}
    with ThreadPoolExecutor(max_workers=16) as pool:
        outputs = pool.map(lambda c: _version(c, top / needs.root_dir), needs.commands)
        ports = pool.map(_answers, needs.ports)
        for command, output in zip(needs.commands, outputs):
            if output is not None:
                versions.setdefault(command.name, output)
        found = [port for port, answers in zip(needs.ports, ports) if answers]
    for path in needs.env_files:
        try:
            env_files[path] = (top / path).read_text("utf-8", "replace")
        except OSError:
            continue
    return Machine(
        versions=versions,
        paths=[p for p in needs.paths if (top / p).exists()],
        env_files=env_files,
        variables=[name for name, value in os.environ.items() if value],
        ports=found,
    )


def _version(command: VersionCommand, root: Path) -> str | None:
    """What a command prints, or nothing when it fails. ``None``: it does not exist."""
    # Windows looks for programs in the current folder first, where the
    # project could have put its own.
    folder = root if command.in_project and not _WINDOWS else Path(tempfile.gettempdir())
    # Through `cmd` for npm and others, which are scripts there.
    start = ["cmd", "/D", "/C"] if _WINDOWS else []
    try:
        done = subprocess.run(
            [*start, command.program, *command.args],
            cwd=folder,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            timeout=_COMMAND_TIME,
            check=False,
        )
    except FileNotFoundError:
        return None
    except (OSError, subprocess.TimeoutExpired):
        return ""
    # `cmd` says so when there is no such program.
    if _WINDOWS and done.returncode in (1, 9009):
        return None
    return done.stdout[:4096].decode("utf-8", "replace") if done.returncode == 0 else ""


def _answers(port: int) -> bool:
    """Whether something listens on a port of this machine."""
    for host in ("127.0.0.1", "::1"):
        try:
            socket.create_connection((host, port), _PORT_TIME).close()
        except OSError:
            continue
        return True
    return False

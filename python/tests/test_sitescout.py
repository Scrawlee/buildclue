import json
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from dataclasses import asdict
from pathlib import Path

import pytest

import sitescout
from sitescout.__main__ import _json

VITE = json.dumps({"scripts": {"build": "vite build"}, "devDependencies": {"vite": "^8.0.0"}})
FIXTURES = Path(__file__).parents[2] / "fixtures"
CASES = json.loads((FIXTURES / "cases.json").read_text("utf-8"))
CHECKS = json.loads((FIXTURES / "checks.json").read_text("utf-8"))


@pytest.mark.parametrize("case", CASES, ids=lambda c: c["name"])
def test_answers_shared_by_every_language(case):
    options = {{"nodeVersions": "node_versions"}.get(k, k): v for k, v in case["options"].items()}
    found = sitescout.detect_all(case["files"], paths=case["paths"], **options)
    assert [json.loads(json.dumps(_json(site))) for site in found] == case["expected"]
    assert sitescout.detect(case["files"], paths=case["paths"], **options) == (found or [None])[0]


@pytest.mark.parametrize("case", CHECKS, ids=lambda c: c["name"])
def test_problems_shared_by_every_language(case):
    found = sitescout.check(case["files"], paths=case["paths"], base_path=case["options"].get("basePath"))
    assert [asdict(p) for p in found] == case["expected"]


def test_typed_result():
    site = sitescout.detect({"package.json": VITE})
    assert site is not None
    assert site.framework == sitescout.Framework(id="vite", name="Vite")
    assert (site.build_command, site.output_dir, site.node_version) == ("npm run build", "dist", 24)
    assert site.package_manager == sitescout.PackageManager(name="npm", version=None)


def test_in_two_steps():
    wanted = sitescout.files_to_read(["a/package.json", "a/src/index.js"])
    assert [f.path for f in wanted] == ["a/package.json"]


def test_bad_options():
    with pytest.raises(ValueError, match="cobol"):
        sitescout.detect({}, tools=["cobol"])  # type: ignore[list-item]


@pytest.fixture
def project(tmp_path):
    (tmp_path / "web/node_modules/astro").mkdir(parents=True)
    (tmp_path / "web/node_modules/astro/package.json").write_text("{}")
    (tmp_path / "web/package.json").write_text(VITE)
    (tmp_path / "web/vite.config.ts").write_text("export default { build: { outDir: 'dïst' } }", "utf-8")
    return tmp_path


def test_directory(project):
    site = sitescout.detect_directory(project)
    assert site is not None
    assert (site.root_dir, site.output_dir) == ("web", "dïst")
    assert sitescout.detect_all_in_directory(project) == [site]
    with pytest.raises(FileNotFoundError):
        sitescout.detect_directory(project / "missing")


def test_built_site(tmp_path):
    (tmp_path / "node_modules").mkdir()
    (tmp_path / "node_modules/a.js").write_text("")
    (tmp_path / "index.html").write_text('<script src="node_modules/a.js"></script><img src=b.png>')
    assert [(p.code, p.target) for p in sitescout.check_directory(tmp_path)] == [("missing_file", "b.png")]
    command = [sys.executable, "-m", "sitescout", "check", str(tmp_path)]
    done = subprocess.run(command, capture_output=True, text=True)
    assert done.returncode == 1
    assert done.stdout.startswith("error    b.png is used but is not in the site.\n         index.html:1\n")
    assert done.stdout.endswith("1 error, 0 warnings\n")


def test_threads(project):
    with ThreadPoolExecutor(8) as pool:
        found = list(pool.map(sitescout.detect_directory, [project] * 200))
    assert len(set(found)) == 1


def test_command_line(project):
    def run(*args):
        command = [sys.executable, "-m", "sitescout", *map(str, args)]
        return subprocess.run(command, capture_output=True, text=True)

    assert json.loads(run("--json", project).stdout)["framework"]["id"] == "vite"
    assert run(project).stdout.startswith("Vite\n  folder   web\n")
    (project / "empty").mkdir()
    assert run(project / "empty").returncode == 1
    assert run(project / "missing").returncode == 2

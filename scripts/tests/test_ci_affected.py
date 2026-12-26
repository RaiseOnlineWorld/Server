"""Tests of the `affected` mapping of scripts/ci.ps1 and scripts/ci.sh (docs/tools/ci.md "affected").

Each test builds a throwaway git repository with a small fake workspace and copies of the two CI
scripts, changes one path, runs `-Scope affected -DryRun` and reads the plan the script prints.
Nothing is built: a fake `cargo` first on PATH answers `cargo metadata` with a fixed graph and fails
on any other command, so a dry run that tried to build would fail the test.

The fake workspace: ro-content depends on ro-db, ro-game on ro-content (so ro-game is a transitive
reverse dependency of ro-db), ro-protocol stands alone.

Run: `python scripts/tests/test_ci_affected.py` (both scripts; needs Windows PowerShell or pwsh and
bash, on Windows the bash of Git for Windows). `python scripts/tests/test_ci_affected.py ShAffected`
runs only the ci.sh half (what `ci.sh --scope ciscripts` runs). A missing shell fails, never skips
(R-TEST-2).
"""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
BASE = "fixture-base"

# name -> (package dir, path dependencies)
PACKAGES = {
    "ro-db": ("crates/ro-db", []),
    "ro-content": ("crates/ro-content", ["ro-db"]),
    "ro-game": ("crates/ro-game", ["ro-content"]),
    "ro-protocol": ("crates/ro-protocol", []),
}

FAKE_CARGO_CMD = (
    "@echo off\r\n"
    'if "%~1"=="metadata" (\r\n'
    '    type "%~dp0metadata.json"\r\n'
    "    exit /b 0\r\n"
    ")\r\n"
    "echo fake cargo: only `cargo metadata` may run in a dry run, got: %* 1>&2\r\n"
    "exit /b 97\r\n"
)

FAKE_CARGO_SH = (
    "#!/bin/sh\n"
    'if [ "$1" = metadata ]; then cat "$(dirname "$0")/metadata.json"; exit 0; fi\n'
    'echo "fake cargo: only cargo metadata may run in a dry run, got: $*" >&2\n'
    "exit 97\n"
)

PLAN_LINE = re.compile(r"^dry run: workspace=(\S+) wide categories=(\S+) crates=(\S+)$", re.M)
CRATES_LINE = re.compile(r"^\s*affected crates \(([^)]*)\): (.*)$", re.M)


def git(repo, *args):
    subprocess.run(
        ["git", *args],
        cwd=repo,
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
    )


def metadata(root):
    packages = []
    for name, (rel, deps) in PACKAGES.items():
        packages.append(
            {
                "name": name,
                "manifest_path": os.path.join(root, *rel.split("/"), "Cargo.toml"),
                "dependencies": [
                    {"name": d, "path": os.path.join(root, *PACKAGES[d][0].split("/")), "kind": None}
                    for d in deps
                ],
            }
        )
    return {"workspace_root": root, "packages": packages}


def windows_bash():
    """The bash of Git for Windows (`bash` on PATH may be the WSL launcher)."""
    exec_path = subprocess.run(["git", "--exec-path"], capture_output=True, text=True, check=True).stdout.strip()
    git_root = Path(exec_path).parents[2]  # <git>/mingw64/libexec/git-core
    for candidate in (git_root / "bin" / "bash.exe", git_root / "usr" / "bin" / "bash.exe"):
        if candidate.is_file():
            return str(candidate)
    raise AssertionError(f"bash of Git for Windows not found under {git_root} (R-TEST-2: never skipped)")


def powershell():
    for name in ("powershell", "pwsh"):
        found = shutil.which(name)
        if found:
            return found
    raise AssertionError("neither powershell nor pwsh on PATH (R-TEST-2: never skipped)")


class Fixture:
    """A throwaway repository; `reset()` brings it back to the base commit between tests."""

    def __init__(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="ci-affected-"))
        self.repo = self.tmp / "repo"
        self.repo.mkdir()
        root = str(self.repo)
        (self.repo / "Cargo.toml").write_text('[workspace]\nmembers = ["crates/*"]\n', encoding="utf-8")
        for name, (rel, deps) in PACKAGES.items():
            d = self.repo / rel
            (d / "src").mkdir(parents=True)
            lines = [f'[package]\nname = "{name}"\nversion = "0.1.0"\n', "[dependencies]\n"]
            lines += [f'{x} = {{ path = "../{x}" }}\n' for x in deps]
            (d / "Cargo.toml").write_text("".join(lines), encoding="utf-8")
            (d / "src" / "lib.rs").write_text("// fixture\n", encoding="utf-8")
        (self.repo / "migrations").mkdir()
        (self.repo / "migrations" / "0001_init.sql").write_text("-- fixture\n", encoding="utf-8")
        (self.repo / "scripts" / "tests").mkdir(parents=True)
        for script in ("ci.ps1", "ci.sh"):
            shutil.copyfile(REPO / "scripts" / script, self.repo / "scripts" / script)
        shutil.copyfile(Path(__file__), self.repo / "scripts" / "tests" / "test_ci_affected.py")
        git(self.repo, "init", "-q")
        git(self.repo, "config", "user.name", "ci-fixture")
        git(self.repo, "config", "user.email", "ci-fixture@invalid")
        git(self.repo, "config", "core.autocrlf", "false")
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-q", "-m", "fixture base")
        git(self.repo, "tag", BASE)
        meta = json.dumps(metadata(root))
        self.bin_ps = self.tmp / "bin-ps"
        self.bin_sh = self.tmp / "bin-sh"
        for b in (self.bin_ps, self.bin_sh):
            b.mkdir()
            (b / "metadata.json").write_text(meta, encoding="utf-8")
        (self.bin_ps / "cargo.cmd").write_text(FAKE_CARGO_CMD, encoding="ascii", newline="")
        sh = self.bin_sh / "cargo"
        sh.write_text(FAKE_CARGO_SH, encoding="ascii", newline="\n")
        sh.chmod(0o755)

    def reset(self):
        git(self.repo, "reset", "-q", "--hard", BASE)
        git(self.repo, "clean", "-q", "-fdx")

    def touch(self, rel):
        p = self.repo / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        with open(p, "a", encoding="utf-8", newline="\n") as f:
            f.write("\n# changed by the test\n" if p.suffix in (".ps1", ".sh", ".py") else "\n// changed\n")

    def close(self):
        shutil.rmtree(self.tmp, ignore_errors=True)


class Plan:
    def __init__(self, output):
        m = PLAN_LINE.search(output)
        # Vacuum guard (R-TEST-3): no plan line means the script never reached the dry-run summary.
        if m is None:
            raise AssertionError(f"no `dry run:` line in the output:\n{output}")
        c = CRATES_LINE.search(output)
        if c is None:
            raise AssertionError(f"no `affected crates (...)` line in the output:\n{output}")
        self.workspace = m.group(1)
        self.wide = set() if m.group(2) == "none" else set(m.group(2).split(","))
        self.crates = set() if m.group(3) == "none" else set(m.group(3).split(","))
        self.crates_mode = c.group(1)
        self.crates_printed = c.group(2).strip()


class AffectedCases:
    """The cases both scripts must agree on (docs/tools/ci.md: ci.ps1 and ci.sh have the same rules)."""

    fixture = None

    @classmethod
    def setUpClass(cls):
        cls.fixture = Fixture()

    @classmethod
    def tearDownClass(cls):
        cls.fixture.close()

    def setUp(self):
        self.fixture.reset()

    def plan(self, changed, no_dependents):
        self.fixture.touch(changed)
        out = self.run_script(no_dependents)
        return Plan(out)

    # --- a crate change

    def test_crate_change_with_the_switch_selects_only_that_crate(self):
        p = self.plan("crates/ro-db/src/lib.rs", no_dependents=True)
        self.assertEqual(p.crates, {"ro-db"})
        self.assertEqual(p.workspace, "no")
        self.assertEqual(p.crates_mode, "changed only, no reverse dependencies")
        self.assertEqual(p.crates_printed, "ro-db")
        self.assertIn("codegen", p.wide)  # the wide category of ro-db stays

    def test_crate_change_without_the_switch_adds_reverse_dependencies_transitively(self):
        p = self.plan("crates/ro-db/src/lib.rs", no_dependents=False)
        self.assertEqual(p.crates, {"ro-db", "ro-content", "ro-game"})
        self.assertEqual(p.workspace, "no")
        self.assertEqual(p.crates_mode, "with reverse dependencies")

    def test_a_leaf_crate_is_the_same_either_way(self):
        for switch in (True, False):
            with self.subTest(no_dependents=switch):
                self.fixture.reset()
                p = self.plan("crates/ro-game/src/lib.rs", no_dependents=switch)
                self.assertEqual(p.crates, {"ro-game"})

    # --- the CI scripts themselves

    def test_ci_script_change_with_the_switch_runs_the_ci_script_tests_not_all(self):
        for script in ("scripts/ci.ps1", "scripts/ci.sh", "scripts/tests/test_ci_affected.py"):
            with self.subTest(script=script):
                self.fixture.reset()
                p = self.plan(script, no_dependents=True)
                self.assertEqual(p.workspace, "no")
                self.assertIn("ciscripts", p.wide)
                self.assertEqual(p.crates, set())

    def test_ci_script_change_without_the_switch_still_selects_all(self):
        for script in ("scripts/ci.ps1", "scripts/ci.sh"):
            with self.subTest(script=script):
                self.fixture.reset()
                p = self.plan(script, no_dependents=False)
                self.assertEqual(p.workspace, "all")

    # --- the Python generators of the official values and what they write (audit C-4)

    def test_a_generator_or_its_tracked_values_select_codegen(self):
        for path in (
            "tools/gathering-stats/generate.py",
            "tools/capture-content/rules.py",
            "data/official-values/gathering/respawn.csv",
            "data/official-values/drop-chances.csv",
        ):
            with self.subTest(path=path):
                self.fixture.reset()
                p = self.plan(path, no_dependents=True)
                self.assertEqual(p.workspace, "no")
                self.assertIn("codegen", p.wide)
                self.assertEqual(p.crates, set())

    def test_a_generated_migration_selects_codegen_beside_db(self):
        p = self.plan("migrations/content/9007_gathering_observed.sql", no_dependents=True)
        self.assertEqual(p.workspace, "no")
        self.assertLessEqual({"db", "codegen"}, p.wide)
        self.assertEqual(p.crates, {"ro-db"})

    def test_a_migration_outside_the_generated_block_selects_db_alone(self):
        p = self.plan("migrations/content/0182_gathering.sql", no_dependents=True)
        self.assertIn("db", p.wide)
        self.assertNotIn("codegen", p.wide)

    # --- what the switch keeps

    def test_wide_categories_stay_with_the_switch(self):
        p = self.plan("migrations/0002_more.sql", no_dependents=True)
        self.assertIn("db", p.wide)
        self.assertEqual(p.crates, {"ro-db"})
        self.assertEqual(p.workspace, "no")

    def test_unknown_paths_still_fail_safe_to_all_with_the_switch(self):
        p = self.plan("somewhere/unknown.txt", no_dependents=True)
        self.assertEqual(p.workspace, "all")


class PsAffected(AffectedCases, unittest.TestCase):
    def run_script(self, no_dependents):
        args = [
            powershell(), "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
            "-File", str(self.fixture.repo / "scripts" / "ci.ps1"),
            "-Scope", "affected", "-Base", BASE, "-DryRun",
        ]
        if no_dependents:
            args.append("-NoDependents")
        env = dict(os.environ)
        env["PATH"] = str(self.fixture.bin_ps) + os.pathsep + env.get("PATH", "")
        r = subprocess.run(args, cwd=self.fixture.repo, env=env, capture_output=True, text=True)
        out = r.stdout + r.stderr
        self.assertEqual(r.returncode, 0, out)
        return out


class ShAffected(AffectedCases, unittest.TestCase):
    def run_script(self, no_dependents):
        bash = windows_bash() if os.name == "nt" else (shutil.which("bash") or "bash")
        args = [bash, "scripts/ci.sh", "--scope", "affected", "--base", BASE, "--dry-run"]
        if no_dependents:
            args.append("--no-dependents")
        env = dict(os.environ)
        env["PATH"] = str(self.fixture.bin_sh) + os.pathsep + env.get("PATH", "")
        r = subprocess.run(args, cwd=self.fixture.repo, env=env, capture_output=True, text=True)
        out = r.stdout + r.stderr
        self.assertEqual(r.returncode, 0, out)
        return out


if __name__ == "__main__":
    unittest.main(verbosity=2)

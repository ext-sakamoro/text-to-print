"""test_check_face_via_foundry.py: the shared product gate scripts/check_face_via_foundry.py, run as each product
repository's CI runs it (a copy in a temp git repository's scripts/, reading the tracked Cargo files)

oracle: the gate's docstring (alice-font only under the Foundry crate; nothing read fails; --require-foundry needs a
lock with the Foundry crate; --report-only prints and exits 0 but still fails when nothing was read)

The Foundry crate's real name is not written here: the copy under test gets FOUNDRY_SHA set to the hash of the
made-up name FAKE, and the fixtures use FAKE
"""
import os
import shutil
import subprocess
import sys
import hashlib
import tempfile
import unittest
from pathlib import Path

GATE = Path(__file__).resolve().parent / "check_face_via_foundry.py"
ENV = dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@t", GIT_COMMITTER_NAME="t",
           GIT_COMMITTER_EMAIL="t@t", GIT_CONFIG_GLOBAL="/dev/null", GIT_CONFIG_NOSYSTEM="1")
FAKE = "fixture-foundry"
LOCK_FOUNDRY = ('[[package]]\nname = "alice-font"\nversion = "0.8.0"\n\n[[package]]\nname = "' + FAKE + '"\n'
                'version = "0.1.0"\ndependencies = [\n "alice-font",\n]\n\n[[package]]\nname = "app"\n'
                'version = "0.1.0"\ndependencies = [\n "' + FAKE + '",\n]\n')
LOCK_PLAIN = '[[package]]\nname = "app"\nversion = "0.1.0"\ndependencies = [\n "serde",\n]\n'


class Gate(unittest.TestCase):
    def repo(self, files: dict) -> Path:
        d = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, d, True)
        (d / "scripts").mkdir()
        src = GATE.read_text(encoding="utf-8")
        line = next(ln for ln in src.splitlines() if ln.startswith("FOUNDRY_SHA = "))
        fake_sha = hashlib.sha256(FAKE.encode()).hexdigest()
        (d / "scripts" / GATE.name).write_text(src.replace(line, f'FOUNDRY_SHA = "{fake_sha}"'), encoding="utf-8")
        for rel, text in files.items():
            (d / rel).parent.mkdir(parents=True, exist_ok=True)
            (d / rel).write_text(text, encoding="utf-8")
        subprocess.run(["git", "init", "-q"], cwd=d, env=ENV, check=True)
        subprocess.run(["git", "add", "-A"], cwd=d, env=ENV, check=True)
        return d

    def run_gate(self, d: Path, *flags: str):
        return subprocess.run([sys.executable, str(d / "scripts" / GATE.name), *flags], cwd=d, env=ENV,
                              capture_output=True, text=True, encoding="utf-8")

    def test_self_test(self):
        p = subprocess.run([sys.executable, str(GATE), "--self-test"], capture_output=True, text=True, encoding="utf-8")
        self.assertEqual(p.returncode, 0, p.stdout + p.stderr)

    def test_product_through_foundry_passes_required(self):
        d = self.repo({"Cargo.toml": '[dependencies]\n' + FAKE + ' = { git = "x" }\n', "Cargo.lock": LOCK_FOUNDRY})
        p = self.run_gate(d, "--require-foundry")
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertIn("1 Cargo.toml, 1 Cargo.lock read (1 with", p.stdout)
        self.assertIn("0 problems", p.stdout)

    def test_real_hash_does_not_match_the_fixture_name(self):
        # (the shipped hash is not the fixture's: a copy that forgot to swap it would see no Foundry crate)
        self.assertNotEqual(hashlib.sha256(FAKE.encode()).hexdigest(),
                            next(ln for ln in GATE.read_text(encoding="utf-8").splitlines()
                                 if ln.startswith("FOUNDRY_SHA = ")).split('"')[1])

    def test_direct_font_dep_fails(self):
        d = self.repo({"Cargo.toml": '[dependencies]\nalice-font = { git = "x" }\n', "Cargo.lock": LOCK_FOUNDRY})
        p = self.run_gate(d)
        self.assertEqual(p.returncode, 1)
        self.assertIn("Cargo.toml: [dependencies] alice-font", p.stderr)

    def test_direct_font_dep_report_only_exits_0_and_prints(self):
        d = self.repo({"Cargo.toml": '[dependencies]\nalice-font = { git = "x" }\n', "Cargo.lock": LOCK_FOUNDRY})
        p = self.run_gate(d, "--report-only")
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertIn("Cargo.toml: [dependencies] alice-font", p.stderr)
        self.assertIn("report only: not failing", p.stdout)

    def test_japanese_messages_under_a_cp1252_stdout(self):
        # (a Windows runner's stdout is cp1252: the gate must still print its Japanese messages, on every OS's CI)
        d = self.repo({"Cargo.toml": '[dependencies]\nalice-font = { git = "x" }\n', "Cargo.lock": LOCK_FOUNDRY})
        p = subprocess.run([sys.executable, str(d / "scripts" / GATE.name), "--report-only"], cwd=d,
                           env=dict(ENV, PYTHONIOENCODING="cp1252"), capture_output=True, text=True, encoding="utf-8")
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertIn("を経由してだけ引く", p.stderr)

    def test_product_without_text_passes_unless_required(self):
        d = self.repo({"Cargo.toml": '[dependencies]\nserde = "1"\n', "Cargo.lock": LOCK_PLAIN})
        self.assertEqual(self.run_gate(d).returncode, 0)
        p = self.run_gate(d, "--require-foundry")
        self.assertEqual(p.returncode, 1)
        self.assertIn("Foundry の crate", p.stderr)

    def test_nothing_read_fails_even_report_only(self):
        d = self.repo({"README.md": "no rust here\n"})
        for flags in ((), ("--report-only",)):
            p = self.run_gate(d, *flags)
            self.assertEqual(p.returncode, 1, (flags, p.stdout))
            self.assertIn("Cargo.toml を 1 つも読んでいない", p.stderr)

    def test_untracked_manifest_is_not_read(self):
        d = self.repo({"Cargo.toml": '[dependencies]\nserde = "1"\n', "Cargo.lock": LOCK_PLAIN})
        (d / "scratch").mkdir()
        (d / "scratch" / "Cargo.toml").write_text('[dependencies]\nalice-font = "0.8"\n', encoding="utf-8")
        self.assertEqual(self.run_gate(d).returncode, 0)

    def test_nested_member_is_read(self):
        d = self.repo({"Cargo.toml": '[workspace]\nmembers = ["app"]\n', "Cargo.lock": LOCK_PLAIN,
                       "app/Cargo.toml": '[dependencies]\nfont = { package = "alice-font", git = "x" }\n'})
        p = self.run_gate(d)
        self.assertEqual(p.returncode, 1)
        self.assertIn("app/Cargo.toml: [dependencies] font", p.stderr)


if __name__ == "__main__":
    unittest.main()

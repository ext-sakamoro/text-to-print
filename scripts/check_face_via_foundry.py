#!/usr/bin/env python3
"""製品は書体を Foundry の crate からだけ引く (alice-font を直接引かない) ことを確かめる

字の輪郭・glyph pack・tile は Foundry の crate が持つ 製品が alice-font を直接引くと、実フォントの輪郭でない
手続きの字形を経由でき、Foundry の検査 (常用・人名用の全字に輪郭がある等) の外で字を描ける
(2026-12-10、ある製品の描画 crate が alice-font を直接引き、し て る を骨格から描いていた)

Foundry の crate の名前は公開しない repo のものなので、平文で持たず sha256 (FOUNDRY_SHA) で持ち、依存の名前を
hash にして比べる 製品 repo のすべてが同じ中身で持つ共有の検査器 (公開の repo にも置く)

見るもの:
- tracked な Cargo.toml のどの依存表 ([dependencies] / [dev-dependencies] / [build-dependencies] /
  [target.*.dependencies] / [workspace.dependencies]、`[dependencies.<name>]` の形も) にも alice-font が無いこと
  (`x = { package = "alice-font", ... }` の改名、`alice-font.workspace = true` の dotted key、引用符付きの key も
  数える TOML として読む (tomllib) ので `#` の注記は読まず、読めない Cargo.toml / Cargo.lock は問題として数える)
- tracked な Cargo.lock で alice-font に依存する package が Foundry の crate だけであること
  (lock に alice-font があるのに Foundry の crate が無い、も常に fail)

読んだ Cargo.toml が 0 件なら fail (空振りを green にしない)
--require-foundry: 字を描く製品用 Foundry の crate を含む Cargo.lock が 0 件でも fail
--report-only: 問題を全部出して exit 0 (まだ移行中の製品) ただし何も読めなかった時は fail のまま
置き場は各 repo の CI と preflight の 1 行 (flag はそこで選ぶ)

使い方:
    python3 scripts/check_face_via_foundry.py [--require-foundry] [--report-only]
    python3 scripts/check_face_via_foundry.py --self-test
"""

from __future__ import annotations

import argparse
import hashlib
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FONT = "alice-font"
# sha256 of the Foundry crate's package name (the name itself is not written in public repositories)
FOUNDRY_SHA = "fba407f6d616b0bb6d0720dda9c1b5385499d71e0dd1a400d754a6401213dda4"
FOUNDRY_WORD = "Foundry の crate"

# (dev_dependencies / build_dependencies: the old spellings, still accepted before edition 2024)
DEP_KEYS = ("dependencies", "dev-dependencies", "build-dependencies", "dev_dependencies", "build_dependencies")


def sha(name: str) -> str:
    return hashlib.sha256(name.encode("utf-8")).hexdigest()


def dep_tables(doc: dict) -> list[tuple[str, dict]]:
    """(表の名前, 依存表) 最上位・[target.<cfg>.*]・[workspace.dependencies]"""
    out = [(k, doc[k]) for k in DEP_KEYS if isinstance(doc.get(k), dict)]
    for cfg, t in (doc.get("target") or {}).items():
        if isinstance(t, dict):
            out += [(f"target.{cfg}.{k}", t[k]) for k in DEP_KEYS if isinstance(t.get(k), dict)]
    ws = doc.get("workspace")
    if isinstance(ws, dict) and isinstance(ws.get("dependencies"), dict):
        out.append(("workspace.dependencies", ws["dependencies"]))
    return out


def manifest_problems(label: str, text: str) -> list[str]:
    """alice-font を宣言している依存 (key が alice-font か、package = "alice-font" の改名)"""
    try:
        doc = tomllib.loads(text)
    except tomllib.TOMLDecodeError as e:
        return [f"{label}: TOML として読めない ({e})"]
    out: list[str] = []
    for table, deps in dep_tables(doc):
        for key, val in deps.items():
            if key == FONT or (isinstance(val, dict) and val.get("package") == FONT):
                out.append(f"{label}: [{table}] {key} ({FONT} は {FOUNDRY_WORD}を経由してだけ引く)")
    return out


def lock_packages(text: str) -> list[tuple[str, list[str]]]:
    """[[package]] ごとの (name, dependencies の名前) dependency の `name version (source)` は name だけ
    読めない lock は ValueError"""
    try:
        doc = tomllib.loads(text)
    except tomllib.TOMLDecodeError as e:
        raise ValueError(str(e)) from e
    return [(str(p.get("name")), [str(d).split(" ", 1)[0] for d in p.get("dependencies", [])])
            for p in doc.get("package", []) if isinstance(p, dict)]


def lock_problems(label: str, text: str, foundry_sha: str = FOUNDRY_SHA) -> tuple[list[str], bool]:
    """(問題, この lock に Foundry の crate があるか)"""
    try:
        pkgs = lock_packages(text)
    except ValueError as e:
        return [f"{label}: TOML として読めない ({e})"], False
    has_foundry = any(sha(n) == foundry_sha for n, _ in pkgs)
    out = [
        f"{label}: {n} が {FONT} に直接依存している ({FONT} を引いてよいのは {FOUNDRY_WORD}だけ)"
        for n, deps in pkgs
        if FONT in deps and sha(n) != foundry_sha
    ]
    if any(n == FONT for n, _ in pkgs) and not has_foundry:
        out.append(f"{label}: {FONT} があるのに {FOUNDRY_WORD}が無い")
    return out, has_foundry


def tracked(pattern: str) -> list[Path]:
    r = subprocess.run(["git", "ls-files", pattern, f"**/{pattern}"], cwd=ROOT, capture_output=True, text=True, check=True)
    return [ROOT / p for p in sorted(set(r.stdout.split()))]


def run(manifests: list[tuple[str, str]], locks: list[tuple[str, str]], require_foundry: bool = False,
        foundry_sha: str = FOUNDRY_SHA) -> tuple[list[str], int]:
    """(問題, Foundry の crate を含む lock の数)"""
    problems: list[str] = []
    if not manifests:
        problems.append("Cargo.toml を 1 つも読んでいない")
    for label, text in manifests:
        problems += manifest_problems(label, text)
    with_foundry = 0
    for label, text in locks:
        p, has = lock_problems(label, text, foundry_sha)
        problems += p
        with_foundry += has
    if require_foundry and with_foundry == 0:
        problems.append(f"{FOUNDRY_WORD}を含む Cargo.lock が 0 件 (字を Foundry 経由で描いていない)")
    return problems, with_foundry


# the self-test and the tests use a made-up name for the Foundry crate, passed by its hash
FAKE = "fixture-foundry"
LOCK_OK = f"""[[package]]
name = "alice-font"
version = "0.8.0"

[[package]]
name = "{FAKE}"
version = "0.1.0"
dependencies = [
 "alice-font",
 "alice-zip",
]

[[package]]
name = "app-render"
version = "0.1.0"
dependencies = [
 "{FAKE}",
]
"""


def self_test() -> int:
    ok_manifest = f'[dependencies]\n{FAKE} = {{ git = "x", branch = "main" }}\n'
    no_text = ('[dependencies]\nserde = "1"\n', '[[package]]\nname = "serde"\nversion = "1.0.0"\n')
    two_versions = LOCK_OK.replace('dependencies = [\n "' + FAKE + '",', 'dependencies = [\n "alice-font 0.8.0 (registry+x)",\n "' + FAKE + '",')
    # (name, manifests, locks, problems wanted, --require-foundry)
    cases = [
        ("ok", [("a/Cargo.toml", ok_manifest)], [("Cargo.lock", LOCK_OK)], 0, True),
        ("direct dep", [("a/Cargo.toml", ok_manifest + 'alice-font = { git = "x" }\n')], [("Cargo.lock", LOCK_OK)], 1, True),
        ("dev dep", [("a/Cargo.toml", ok_manifest + '[dev-dependencies]\n"alice-font" = "0.8"\n')], [("Cargo.lock", LOCK_OK)], 1, True),
        ("target dep", [("a/Cargo.toml", "[target.'cfg(unix)'.dependencies]\nalice-font = \"0.8\"\n")], [("Cargo.lock", LOCK_OK)], 1, True),
        ("workspace dep", [("Cargo.toml", "[workspace.dependencies]\nalice-font = \"0.8\"\n")], [("Cargo.lock", LOCK_OK)], 1, True),
        ("renamed", [("a/Cargo.toml", '[dependencies]\nfont = { package = "alice-font", git = "x" }\n')], [("Cargo.lock", LOCK_OK)], 1, True),
        ("subtable", [("a/Cargo.toml", "[dependencies.alice-font]\ngit = \"x\"\n")], [("Cargo.lock", LOCK_OK)], 1, True),
        ("lock direct", [("a/Cargo.toml", ok_manifest)], [("Cargo.lock", LOCK_OK.replace('dependencies = [\n "' + FAKE + '",', 'dependencies = [\n "alice-font",\n "' + FAKE + '",'))], 1, True),
        ("lock direct, two versions", [("a/Cargo.toml", ok_manifest)], [("Cargo.lock", two_versions)], 1, True),
        ("lock without foundry", [("a/Cargo.toml", ok_manifest)], [("Cargo.lock", '[[package]]\nname = "alice-font"\nversion = "0.8.0"\n')], 2, True),
        ("lock without foundry, not required", [("a/Cargo.toml", ok_manifest)], [("Cargo.lock", '[[package]]\nname = "alice-font"\nversion = "0.8.0"\n')], 1, False),
        ("no manifest", [], [("Cargo.lock", LOCK_OK)], 1, True),
        ("dotted workspace", [("a/Cargo.toml", "[dependencies]\nalice-font.workspace = true\n")], [("Cargo.lock", LOCK_OK)], 1, True),
        ("dotted git", [("a/Cargo.toml", '[dependencies]\nalice-font.git = "x"\n')], [("Cargo.lock", LOCK_OK)], 1, True),
        ("single-quoted key", [("a/Cargo.toml", "[dependencies]\n'alice-font' = \"0.8\"\n")], [("Cargo.lock", LOCK_OK)], 1, True),
        ("single-quoted package", [("a/Cargo.toml", "[dependencies]\nfont = { package = 'alice-font', git = \"x\" }\n")], [("Cargo.lock", LOCK_OK)], 1, True),
        ("spaced header", [("a/Cargo.toml", "[ dependencies ]\nalice-font = \"0.8\"\n")], [("Cargo.lock", LOCK_OK)], 1, True),
        ("quoted subtable", [("a/Cargo.toml", '[dependencies."alice-font"]\ngit = "x"\n')], [("Cargo.lock", LOCK_OK)], 1, True),
        ("renamed subtable", [("a/Cargo.toml", '[dependencies.font]\npackage = "alice-font"\ngit = "x"\n')], [("Cargo.lock", LOCK_OK)], 1, True),
        ("old dev spelling", [("a/Cargo.toml", '[dev_dependencies]\nalice-font = "0.8"\n')], [("Cargo.lock", LOCK_OK)], 1, True),
        ("old build spelling", [("a/Cargo.toml", "[target.'cfg(unix)'.build_dependencies]\nalice-font = \"0.8\"\n")], [("Cargo.lock", LOCK_OK)], 1, True),
        ("build dep", [("a/Cargo.toml", '[build-dependencies]\nalice-font = "0.8"\n')], [("Cargo.lock", LOCK_OK)], 1, True),
        ("unreadable manifest", [("a/Cargo.toml", "[dependencies\nalice-font = 1\n")], [("Cargo.lock", LOCK_OK)], 1, True),
        ("unreadable lock", [("a/Cargo.toml", ok_manifest)], [("Cargo.lock", "[[package]\n")], 2, True),
        ("comment only", [("a/Cargo.toml", ok_manifest + '# alice-font = "0.8"\n')], [("Cargo.lock", LOCK_OK)], 0, True),
        ("other table", [("a/Cargo.toml", '[package.metadata.x]\nalice-font = "note"\n')], [("Cargo.lock", LOCK_OK)], 0, True),
        ("no text product", [("a/Cargo.toml", no_text[0])], [("Cargo.lock", no_text[1])], 0, False),
        ("no text product, required", [("a/Cargo.toml", no_text[0])], [("Cargo.lock", no_text[1])], 1, True),
        ("no lock, required", [("a/Cargo.toml", ok_manifest)], [], 1, True),
        ("another name is not the Foundry crate", [("a/Cargo.toml", ok_manifest)], [("Cargo.lock", LOCK_OK.replace(FAKE, "fixture-other"))], 3, True),
    ]
    failed = 0
    for name, manifests, locks, want, req in cases:
        got, _ = run(manifests, locks, req, sha(FAKE))
        if len(got) != want:
            print(f"self-test {name}: {len(got)} problems, want {want}: {got}", file=sys.stderr)
            failed += 1
    print(f"check_face_via_foundry self-test: {len(cases) - failed}/{len(cases)} cases")
    return 1 if failed else 0


def main() -> int:
    # (the messages are Japanese: a Windows runner's stdout defaults to cp1252 and would raise on them)
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument("--require-foundry", action="store_true", help="a Cargo.lock with the Foundry crate must exist")
    ap.add_argument("--report-only", action="store_true", help="print the problems and exit 0 (a product still moving)")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    manifests = [(p.relative_to(ROOT).as_posix(), p.read_text(encoding="utf-8")) for p in tracked("Cargo.toml")]
    locks = [(p.relative_to(ROOT).as_posix(), p.read_text(encoding="utf-8")) for p in tracked("Cargo.lock")]
    problems, with_foundry = run(manifests, locks, a.require_foundry)
    for p in problems:
        print(f"check_face_via_foundry: {p}", file=sys.stderr)
    mode = " (report only: not failing)" if a.report_only and problems else ""
    print(f"check_face_via_foundry: {len(manifests)} Cargo.toml, {len(locks)} Cargo.lock read "
          f"({with_foundry} with {FOUNDRY_WORD}), {len(problems)} problems{mode}")
    if a.report_only and manifests:
        return 0
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""Generate the third-party licence bundle for the Rusty binaries.

Reads the locked dependency graph with `cargo metadata --locked`, keeps the
packages that are compiled into the shipped binaries (`daw-ui`,
`daw-plugin-host`) on x86_64 Linux through normal (non-dev, non-build)
dependency edges, and writes:

  THIRD_PARTY_LICENSES.txt  every shipped crate, its declared licence, and the
                            full licence and notice texts it publishes, plus
                            the fonts embedded in the binary.
  docs/DEPENDENCIES.md      the full locked inventory, marking what ships.

When a published crate has no licence file, the canonical SPDX text from
`licenses/` is used, with a copyright line naming the crate's authors.

  --check   regenerate in memory and fail if the committed files differ.
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = "x86_64-unknown-linux-gnu"
SHIPPED_ROOTS = ("daw-ui", "daw-plugin-host")
LICENSE_NAME = re.compile(r"^(LICEN[CS]E|COPYING|NOTICE|UNLICENSE|COPYRIGHT|OFL|UFL)", re.I)
NESTED_NAME = re.compile(r"(LICEN[CS]E|COPYING|NOTICE|OFL|UFL)", re.I)
# Fonts compiled into egui's default font set ship inside the binary.
EXTRA_FILES = {"epaint_default_fonts": ["fonts/Hack-Regular.txt"]}
SPDX_TEXTS = {"MIT", "Apache-2.0", "MPL-2.0", "CC0-1.0"}
EMBEDDED_ASSETS = [
    ("Archivo Medium, Archivo Expanded ExtraBold", "OFL-1.1", "assets/fonts/OFL-Archivo.txt"),
    ("IBM Plex Mono Regular and Medium", "OFL-1.1", "assets/fonts/OFL-IBMPlexMono.txt"),
]


def metadata() -> dict:
    out = subprocess.run(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return json.loads(out)


def shipped_ids(meta: dict) -> set[str]:
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    stack = [i for i in meta["workspace_members"] if packages[i]["name"] in SHIPPED_ROOTS]
    seen: set[str] = set()
    while stack:
        current = stack.pop()
        if current in seen:
            continue
        seen.add(current)
        for dep in nodes[current]["deps"]:
            if any(kind["kind"] is None for kind in dep["dep_kinds"]):
                stack.append(dep["pkg"])
    return seen


def licence_files(package: dict) -> list[Path]:
    base = Path(package["manifest_path"]).parent
    found = [p for p in base.iterdir() if p.is_file() and LICENSE_NAME.match(p.name)]
    for child in base.iterdir():
        if child.is_dir() and child.name not in {"src", "tests", "benches", "examples", "target"}:
            found += [p for p in child.iterdir() if p.is_file() and NESTED_NAME.search(p.name)]
    for extra in EXTRA_FILES.get(package["name"], []):
        path = base / extra
        if path.is_file() and path not in found:
            found.append(path)
    return sorted(set(found), key=lambda p: str(p.relative_to(base)).lower())


def spdx_ids(expression: str | None) -> list[str]:
    if not expression:
        return []
    ids = re.findall(r"[A-Za-z0-9.\-+]+", expression.replace("/", " OR "))
    return [i for i in dict.fromkeys(ids) if i not in {"OR", "AND", "WITH"}]


def read_text(path: Path) -> str:
    return path.read_bytes().decode("utf-8", errors="replace").replace("\r\n", "\n").strip() + "\n"


def build(meta: dict) -> tuple[str, str, list[str]]:
    packages = {p["id"]: p for p in meta["packages"]}
    workspace = set(meta["workspace_members"])
    ships = shipped_ids(meta)
    shipped = sorted(
        (packages[i] for i in ships if i not in workspace),
        key=lambda p: (p["name"], p["version"]),
    )
    problems: list[str] = []
    texts: dict[str, tuple[str, str]] = {}  # digest -> (label, text)

    def text_ref(label: str, text: str) -> str:
        digest = hashlib.sha256(text.encode()).hexdigest()[:12]
        texts.setdefault(digest, (label, text))
        return digest

    entries = []
    for package in shipped:
        name, version = package["name"], package["version"]
        files = licence_files(package)
        base = Path(package["manifest_path"]).parent
        refs = []
        for path in files:
            refs.append((str(path.relative_to(base)), text_ref(f"{name} {path.name}", read_text(path))))
        # No top-level licence file: the crate's own code licence is missing,
        # even if nested files cover bundled assets (fonts, for example).
        if not any(path.parent == base for path in files):
            ids = spdx_ids(package.get("license"))
            authors = ", ".join(package.get("authors") or []) or f"the {name} authors"
            for licence in ids:
                source = ROOT / "licenses" / f"{licence}.txt"
                if licence not in SPDX_TEXTS or not source.is_file():
                    if not files:
                        problems.append(f"{name} {version}: no licence file and no canonical text for {licence}")
                    continue
                text = read_text(source)
                if licence == "MIT":
                    text = text.replace("<year> <copyright holders>", authors)
                refs.append((f"{licence} (canonical SPDX text; the crate ships no licence file)", text_ref(f"{name} {licence}", text)))
        if not refs:
            problems.append(f"{name} {version}: no licence text found")
        entries.append((package, refs))

    lines = [
        "THIRD-PARTY SOFTWARE NOTICES AND LICENCES FOR RUSTY",
        "=" * 52,
        "",
        "Rusty (Rustie) is licensed under MIT OR Apache-2.0; see LICENSE-MIT and",
        "LICENSE-APACHE. The binaries `rusty` (daw-ui) and `rusty-plugin-host`",
        "(daw-plugin-host) include the third-party components listed below.",
        "",
        "Generated by scripts/generate-third-party-notices.py from Cargo.lock",
        f"for {TARGET}. Only packages compiled into the shipped binaries are",
        "listed; development and build-time tools are not distributed. Do not",
        "edit by hand: run the script after changing dependencies.",
        "",
        "Where a crate is offered under a choice of licences (\"A OR B\"), Rusty",
        "redistributes it under any one of them; all published texts are kept.",
        "No third-party plug-in, SoundFont bank or sample library is distributed.",
        "",
        "",
        "PART 1. ASSETS EMBEDDED IN THE BINARY",
        "-" * 37,
        "",
    ]
    for label, licence, path in EMBEDDED_ASSETS:
        source = ROOT / path
        if not source.is_file():
            problems.append(f"missing asset licence {path}")
            continue
        ref = text_ref(label, read_text(source))
        lines += [f"{label}", f"  Licence: {licence}", f"  Source: {path}", f"  Text: [{ref}]", ""]
    lines += ["", f"PART 2. RUST CRATES ({len(entries)})", "-" * 24, ""]
    for package, refs in entries:
        lines.append(f"{package['name']} {package['version']}")
        lines.append(f"  Licence: {package.get('license') or package.get('license_file') or 'UNDECLARED'}")
        if package.get("repository"):
            lines.append(f"  Repository: {package['repository']}")
        for file_label, ref in refs:
            lines.append(f"  {file_label}: [{ref}]")
        lines.append("")
    lines += ["", f"PART 3. LICENCE AND NOTICE TEXTS ({len(texts)} unique)", "-" * 40, ""]
    for digest, (label, text) in sorted(texts.items(), key=lambda item: item[1][0].lower()):
        lines += ["=" * 72, f"[{digest}] first used by: {label}", "=" * 72, "", text.rstrip("\n"), ""]
    bundle = "\n".join(lines).rstrip("\n") + "\n"

    inventory = [
        "# Locked dependency inventory",
        "",
        "Generated by `scripts/generate-third-party-notices.py` from `Cargo.lock` "
        f"for `{TARGET}`. **Ships** marks packages compiled into the released binaries; "
        "the others are development, test or build-time only. Full licence texts for "
        "everything that ships are in [`THIRD_PARTY_LICENSES.txt`](../THIRD_PARTY_LICENSES.txt).",
        "",
        "| Package | Version | Declared licence | Ships |",
        "|---|---|---|---|",
    ]
    for package in sorted(
        (p for i, p in packages.items() if i not in workspace),
        key=lambda p: (p["name"], p["version"]),
    ):
        ships_mark = "yes" if package["id"] in ships else "no"
        inventory.append(
            f"| {package['name']} | {package['version']} | {package.get('license') or 'UNDECLARED'} | {ships_mark} |"
        )
    return bundle, "\n".join(inventory) + "\n", problems


def main() -> int:
    check = "--check" in sys.argv[1:]
    bundle, inventory, problems = build(metadata())
    outputs = {ROOT / "THIRD_PARTY_LICENSES.txt": bundle, ROOT / "docs" / "DEPENDENCIES.md": inventory}
    for problem in problems:
        print(f"licence problem: {problem}", file=sys.stderr)
    if check:
        stale = [p for p, text in outputs.items() if not p.is_file() or p.read_text() != text]
        for path in stale:
            print(f"out of date: {path.relative_to(ROOT)} (run scripts/generate-third-party-notices.py)", file=sys.stderr)
        return 1 if stale or problems else 0
    for path, text in outputs.items():
        path.write_text(text)
        print(f"wrote {path.relative_to(ROOT)} ({len(text)} bytes)")
    return 1 if problems else 0


if __name__ == "__main__":
    os.chdir(ROOT)
    sys.exit(main())

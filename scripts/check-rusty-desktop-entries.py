#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Warn when an additional Rusty desktop entry targets another executable."""

from __future__ import annotations

import argparse
import os
import re
import shlex
import shutil
import sys
from pathlib import Path

RUSTY_NAME = re.compile(r"(?<![A-Za-z0-9])rust(?:y|ie)(?![A-Za-z0-9])", re.IGNORECASE)
ASSIGNMENT = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*=")


def executable_from(exec_value: str) -> Path | None:
    """Return the executable named by a Desktop Entry Exec value without running it."""
    try:
        words = shlex.split(exec_value, posix=True)
    except ValueError:
        return None
    if not words:
        return None

    index = 0
    first = Path(words[index]).name
    if first == "env":
        index += 1
        while index < len(words) and (
            words[index].startswith("-") or ASSIGNMENT.match(words[index])
        ):
            index += 1
    if index >= len(words):
        return None

    raw = words[index]
    if raw.startswith("%") or "$" in raw:
        return None
    expanded = Path(os.path.expanduser(raw))
    if expanded.is_absolute() or "/" in raw:
        return expanded.resolve(strict=False)
    resolved = shutil.which(raw)
    return Path(resolved).resolve(strict=False) if resolved else None


def desktop_fields(path: Path) -> tuple[list[str], list[tuple[str, str]]]:
    """Read localized names and every section's Exec value from a desktop file."""
    names: list[str] = []
    execs: list[tuple[str, str]] = []
    section = "Desktop Entry"
    try:
        lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
    except OSError:
        return names, execs
    for line in lines:
        stripped = line.strip()
        if stripped.startswith("[") and stripped.endswith("]"):
            section = stripped[1:-1]
        elif stripped.startswith(("Name=", "GenericName=")):
            names.append(stripped.split("=", 1)[1])
        elif stripped.startswith("Name[") and "]=" in stripped:
            names.append(stripped.split("=", 1)[1])
        elif stripped.startswith("Exec="):
            execs.append((section, stripped.split("=", 1)[1]))
    return names, execs


def find_stale_entries(
    applications_dir: Path, accepted_executables: set[Path]
) -> list[tuple[Path, str, str, Path | None]]:
    findings: list[tuple[Path, str, str, Path | None]] = []
    if not applications_dir.is_dir():
        return findings
    for entry in sorted(applications_dir.glob("*.desktop")):
        names, execs = desktop_fields(entry)
        targets = [(section, value, executable_from(value)) for section, value in execs]
        looks_like_rusty = any(RUSTY_NAME.search(name) for name in names) or any(
            RUSTY_NAME.search(value) for _, value in execs
        )
        if not looks_like_rusty:
            continue
        for section, value, target in targets:
            if target is not None and target not in accepted_executables:
                findings.append((entry, section, value, target))
    return findings


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--applications-dir", type=Path, required=True)
    parser.add_argument("--launcher", type=Path, required=True)
    parser.add_argument("--current-binary", type=Path, required=True)
    args = parser.parse_args()
    accepted = {
        args.launcher.expanduser().resolve(strict=False),
        args.current_binary.expanduser().resolve(strict=False),
    }
    for entry, section, value, target in find_stale_entries(
        args.applications_dir, accepted
    ):
        print(
            "Warning: another Rusty desktop action targets a different executable:\n"
            f"  file: {entry}\n  section: [{section}]\n  Exec={value}\n"
            f"  resolved executable: {target}",
            file=sys.stderr,
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

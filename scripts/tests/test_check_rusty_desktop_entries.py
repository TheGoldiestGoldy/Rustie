#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later

from __future__ import annotations

import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CHECKER = ROOT / "scripts" / "check-rusty-desktop-entries.py"


class DesktopEntryCheckTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.apps = self.root / "applications"
        self.apps.mkdir()
        self.launcher = self.root / "bin with space" / "rusty"
        self.current = self.root / "opt" / "rusty" / "current" / "rusty"
        self.launcher.parent.mkdir()
        self.current.parent.mkdir(parents=True)
        self.launcher.touch()
        self.current.touch()

    def tearDown(self) -> None:
        self.temp.cleanup()

    def run_checker(self) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [
                "python3",
                str(CHECKER),
                "--applications-dir",
                str(self.apps),
                "--launcher",
                str(self.launcher),
                "--current-binary",
                str(self.current),
            ],
            check=False,
            capture_output=True,
            text=True,
        )

    def write(self, name: str, body: str) -> Path:
        path = self.apps / name
        path.write_text(body, encoding="utf-8")
        return path

    def test_canonical_quoted_and_env_wrapped_launchers_are_accepted(self) -> None:
        self.write(
            "rusty.desktop",
            "[Desktop Entry]\nName=Rusty\n"
            f'Exec="{self.launcher}" %F\n'
            "[Desktop Action Safe]\nName=Safe mode\n"
            f'Exec=/usr/bin/env RUST_LOG=debug "{self.current}" --safe\n',
        )
        result = self.run_checker()
        self.assertEqual(result.returncode, 0)
        self.assertEqual(result.stderr, "")

    def test_stale_primary_launcher_warns(self) -> None:
        stale = self.root / "old" / "rusty-factory-preview"
        self.write(
            "preview.desktop",
            f"[Desktop Entry]\nName=Rustie — Factory Preview\nExec={stale}\n",
        )
        result = self.run_checker()
        self.assertIn("different executable", result.stderr)
        self.assertIn(str(stale), result.stderr)

    def test_secondary_action_is_checked(self) -> None:
        stale = self.root / "old" / "rusty"
        self.write(
            "actions.desktop",
            "[Desktop Entry]\nName=Rusty\n"
            f'Exec="{self.launcher}"\n'
            "[Desktop Action Old]\nName=Old build\n"
            f"Exec={stale}\n",
        )
        result = self.run_checker()
        self.assertIn("[Desktop Action Old]", result.stderr)
        self.assertEqual(result.stderr.count("different executable"), 1)

    def test_symlinked_entry_is_scanned(self) -> None:
        source = self.root / "stale.desktop"
        source.write_text(
            "[Desktop Entry]\nName=Rusty Legacy\nExec=/tmp/rusty-old\n",
            encoding="utf-8",
        )
        (self.apps / "stale.desktop").symlink_to(source)
        self.assertIn("stale.desktop", self.run_checker().stderr)

    def test_missing_or_malformed_exec_does_not_claim_a_different_build(self) -> None:
        self.write("missing.desktop", "[Desktop Entry]\nName=Rusty Notes\n")
        self.write(
            "malformed.desktop",
            "[Desktop Entry]\nName=Rusty Broken\nExec=\"unterminated\n",
        )
        self.assertEqual(self.run_checker().stderr, "")

    def test_rusty_must_be_a_name_token_not_part_of_an_unrelated_word(self) -> None:
        self.write(
            "unrelated.desktop",
            "[Desktop Entry]\nName=Trusty Backup for Crusty Files\nExec=/usr/bin/true\n",
        )
        self.assertEqual(self.run_checker().stderr, "")


if __name__ == "__main__":
    unittest.main()

#!/usr/bin/env python3
"""Black-box acceptance tests for AIKYA Milestone 02:
- docs/contracts.md, GLOSSARY.md, docs/adr/0001..0004
- registry/keybinds.toml & scripts/keybinds-check
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
import textwrap
import tomllib
import unittest
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parent.parent
KEYBINDS_CHECK = REPO_ROOT / "scripts" / "keybinds-check"
REGISTRY_PATH = REPO_ROOT / "registry" / "keybinds.toml"

REQUIRED_LAYERS = frozenset(
    {"kitty", "tmux", "fish", "fzf", "television", "neovim", "superfile"}
)


def run_cli(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(KEYBINDS_CHECK), *args],
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
        timeout=15,
    )


class TestLiveRegistryAndCli(unittest.TestCase):
    def test_01_live_registry_passes_across_all_seven_layers(self) -> None:
        with REGISTRY_PATH.open("rb") as fh:
            data = tomllib.load(fh)
        layers = {entry["layer"] for entry in data.get("bindings", [])}
        self.assertEqual(layers, REQUIRED_LAYERS)

        res = run_cli("--check")
        self.assertEqual(res.returncode, 0, msg=f"stderr={res.stderr}\nstdout={res.stdout}")
        self.assertIn("OK", res.stdout)
        self.assertIn("7 layers", res.stdout)
        self.assertIn("0 collisions", res.stdout)

    def test_05_generate_markdown_documents_all_layers_and_chords(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-kb-gen-") as td:
            out_md = Path(td) / "KEYBINDS_GENERATED.md"
            res = run_cli("--generate", str(out_md))
            self.assertEqual(res.returncode, 0, msg=res.stderr)
            self.assertTrue(out_md.is_file())
            # Atomic temp file must be cleaned up (only target file present)
            self.assertEqual([p.name for p in Path(td).iterdir()], ["KEYBINDS_GENERATED.md"])

            md = out_md.read_text(encoding="utf-8")
            self.assertIn("# Keybindings Reference", md)
            for heading in (
                "## Kitty",
                "## Tmux",
                "## Fish",
                "## Fzf",
                "## Television (`tv`)",
                "## Neovim",
                "## Superfile (`spf`)",
                "## Cross-Layer Routing & Workarounds",
            ):
                self.assertIn(heading, md)

            for chord in (
                "`Prefix T`",
                "`Prefix N`",
                "`Prefix g`",
                "`Prefix u`",
                "`Prefix e`",
                "`Prefix E`",
                "`Prefix .`",
                "`C-g`",
                "`kitty_mod+f10`",
            ):
                self.assertIn(chord, md)
            # Kitty mod metadata explains kitty_mod = ctrl+shift (Ctrl-Shift-F10)
            self.assertIn("ctrl+shift", md)
            # Markdown table rows exist
            self.assertIn("| Scope / Mode | Key | Action | Source |", md)

    def test_06_verify_configs_passes_with_zero_drift(self) -> None:
        res = run_cli("--verify-configs")
        self.assertEqual(res.returncode, 0, msg=f"stderr={res.stderr}\nstdout={res.stdout}")
        self.assertIn("verify-configs: checked", res.stdout)
        self.assertEqual(res.stderr.strip(), "")

    def test_06b_verify_configs_exits_nonzero_on_drift(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-kb-drift-") as td:
            root = Path(td)
            (root / "kitty").mkdir()
            (root / "kitty" / "kitty.conf").write_text("map kitty_mod+f12 launch\n", encoding="utf-8")
            res = run_cli("--repo-root", str(root), "--verify-configs")
            self.assertEqual(res.returncode, 1, msg=f"stderr={res.stderr}\nstdout={res.stdout}")
            self.assertIn("config drift notices", res.stderr)
            self.assertIn("kitty/kitty.conf missing kitty_mod+f10 mapping", res.stderr)

    def test_missing_registry_exits_2(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-kb-miss-") as td:
            missing = Path(td) / "does-not-exist.toml"
            res = run_cli("--registry", str(missing), "--check")
            self.assertEqual(res.returncode, 2)


class TestSyntheticCollisionAndShadowing(unittest.TestCase):
    def _check_toml(self, toml_text: str) -> subprocess.CompletedProcess[str]:
        with tempfile.TemporaryDirectory(prefix="ak-kb-syn-") as td:
            reg = Path(td) / "keybinds.toml"
            reg.write_text(textwrap.dedent(toml_text).lstrip(), encoding="utf-8")
            return run_cli("--registry", str(reg), "--check")

    def test_02a_same_layer_exact_collision_fails(self) -> None:
        res = self._check_toml(
            """
            [meta]
            version = 1

            [[bindings]]
            layer = "tmux"
            scope = "prefix"
            key = "g"
            action = "Native Git workbench"
            source = "tmux/conf/keymaps-git.conf"

            [[bindings]]
            layer = "tmux"
            scope = "prefix"
            key = "Prefix g"
            action = "Duplicate binding"
            source = "tmux/conf/keymaps.conf"
            """
        )
        self.assertNotEqual(res.returncode, 0)
        self.assertIn("EXACT COLLISION", res.stderr)

    def test_02b_superfile_global_vs_normal_exact_collision_fails(self) -> None:
        res = self._check_toml(
            """
            [meta]
            version = 1

            [[bindings]]
            layer = "superfile"
            scope = "global"
            key = "e"
            action = "Open file in editor"
            source = "superfile/hotkeys.toml"

            [[bindings]]
            layer = "superfile"
            scope = "normal"
            key = "e"
            action = "Conflicting normal action"
            source = "superfile/hotkeys.toml"
            """
        )
        self.assertNotEqual(res.returncode, 0)
        self.assertIn("EXACT COLLISION", res.stderr)

    def test_02c_kitty_mod_vs_tmux_or_fish_collision_fails(self) -> None:
        res = self._check_toml(
            """
            [meta]
            version = 1
            kitty_mod = "ctrl+shift"

            [[bindings]]
            layer = "kitty"
            scope = "global"
            key = "kitty_mod+f10"
            action = "Launch Fish OS window"
            source = "kitty/kitty.conf"

            [[bindings]]
            layer = "fish"
            scope = "insert"
            key = "C-S-f10"
            action = "Conflicting inner chord"
            source = "fish/config.fish"
            """
        )
        self.assertNotEqual(res.returncode, 0)
        self.assertIn("CROSS-LAYER SHADOWING", res.stderr)

    def test_02d_tmux_root_vs_inner_layer_without_pass_through_fails(self) -> None:
        res = self._check_toml(
            """
            [meta]
            version = 1

            [[bindings]]
            layer = "tmux"
            scope = "root"
            key = "C-j"
            action = "Select pane down"
            source = "tmux/conf/navigation.conf"

            [[bindings]]
            layer = "neovim"
            scope = "n"
            key = "<C-j>"
            action = "Navigate down"
            source = "nvim/lua/plugins/navigation.lua"
            """
        )
        self.assertNotEqual(res.returncode, 0)
        self.assertIn("CROSS-LAYER INTERCEPTION", res.stderr)

    def test_03a_neovim_prefix_shadowing_fails(self) -> None:
        res = self._check_toml(
            """
            [meta]
            version = 1

            [[bindings]]
            layer = "neovim"
            scope = "n"
            key = "<leader>g"
            action = "Single-key Git action"
            source = "nvim/lua/plugins/git.lua"

            [[bindings]]
            layer = "neovim"
            scope = "n"
            key = "<leader>gt"
            action = "Git status picker"
            source = "nvim/lua/plugins/navigation.lua"
            """
        )
        self.assertNotEqual(res.returncode, 0)
        self.assertIn("PREFIX SHADOWING", res.stderr)

    def test_03b_fish_two_chord_prefix_shadowing_fails(self) -> None:
        res = self._check_toml(
            """
            [meta]
            version = 1

            [[bindings]]
            layer = "fish"
            scope = "insert"
            key = "\\\\cx"
            action = "Shadowing single chord"
            source = "fish/config.fish"

            [[bindings]]
            layer = "fish"
            scope = "insert"
            key = "\\\\cx\\\\ce"
            action = "Edit command buffer"
            source = "fish/config.fish"
            """
        )
        self.assertNotEqual(res.returncode, 0)
        self.assertIn("PREFIX SHADOWING", res.stderr)

    def test_04_missing_pass_through_apps_coverage_fails(self) -> None:
        raw = REGISTRY_PATH.read_text(encoding="utf-8")
        # Strip "tv" from pass_through_apps in a copy of the live registry
        mutated = raw.replace('"tv", ', "").replace(', "tv"', "")
        self.assertNotEqual(raw, mutated, "Expected live registry to include 'tv' in pass_through_apps")

        res = self._check_toml(mutated)
        self.assertNotEqual(res.returncode, 0)
        self.assertIn("CROSS-LAYER PASS-THROUGH MISSING APP IN PATTERN", res.stderr)
        self.assertIn("television", res.stderr)

    def test_04b_pass_through_to_fish_line_editor_rejected(self) -> None:
        res = self._check_toml(
            """
            [meta]
            version = 1

            [[bindings]]
            layer = "tmux"
            scope = "root"
            key = "C-l"
            action = "Navigate right"
            source = "tmux/conf/plugins.conf"
            cross_layer = "pass_through"
            pass_through_apps = ["nvim", "fish"]

            [[bindings]]
            layer = "fish"
            scope = "insert"
            key = "C-l"
            action = "Clear screen"
            source = "fish/config.fish"
            cross_layer = "pass_through"
            """
        )
        self.assertNotEqual(res.returncode, 0)
        self.assertIn("CROSS-LAYER INVALID PASS-THROUGH", res.stderr)


class TestContractsGlossaryAndAdrs(unittest.TestCase):
    def test_07a_contracts_doc_contains_required_sections(self) -> None:
        contracts = REPO_ROOT / "docs" / "contracts.md"
        self.assertTrue(contracts.is_file(), "docs/contracts.md missing")
        text = contracts.read_text(encoding="utf-8")

        for required in (
            "## 1. Session, Worktree & Managed Editor Socket Contract",
            "## 2. Superfile Contracts",
            "## 3. Unified Theme Switching Contract",
            "## 4. Backup-Safe `sync` CLI Contract",
            "## 5. Graceful Degradation, Security, Untrusted Repo & RHEL 9/10 SSH Contracts",
            "sun_path",
            "<= 100",
            "runtime_theme_state",
            "Untrusted Repository",
            ".envrc",
            ".nvim-tasks.json",
            "RHEL 9/10",
            "tmux 3.2a+",
        ):
            self.assertIn(required, text, msg=f"Missing '{required}' in docs/contracts.md")

    def test_07b_glossary_exists_with_domain_terms(self) -> None:
        glossary = REPO_ROOT / "GLOSSARY.md"
        self.assertTrue(glossary.is_file(), "GLOSSARY.md missing")
        text = glossary.read_text(encoding="utf-8")
        for term in (
            "**Runway**",
            "**Managed Editor**",
            "**Session Identity**",
            "**Worktree Identity**",
            "**Runtime Root**",
            "**Runtime Theme State**",
            "**Backup Manifest**",
            "**Untrusted Repository**",
            "**Keybinding Registry**",
        ):
            self.assertIn(term, text, msg=f"Missing glossary term {term}")

    def test_07c_adrs_0001_through_0004_exist_and_have_headings(self) -> None:
        expected_adrs = {
            "0001-ownership-and-zero-daemon.md": "# ADR 0001:",
            "0002-non-symlink-sync.md": "# ADR 0002:",
            "0003-discovery-division-tv-fzf-zoxide.md": "# ADR 0003:",
            "0004-worktree-and-ssh-isolation.md": "# ADR 0004:",
        }
        adr_dir = REPO_ROOT / "docs" / "adr"
        for filename, heading_prefix in expected_adrs.items():
            path = adr_dir / filename
            self.assertTrue(path.is_file(), msg=f"Missing ADR: {path}")
            content = path.read_text(encoding="utf-8")
            self.assertIn(heading_prefix, content)
            self.assertIn("## Considered Options", content)
            self.assertIn("## Consequences", content)


if __name__ == "__main__":
    unittest.main()

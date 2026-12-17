#!/usr/bin/env python3
"""Black-box acceptance tests for AIKYA Milestone 10:
- Deterministic theme-gen across all Rosé Pine dark/light adapters
- Zero LazyGit writes and strict preservation of btop.conf, unmanaged k9s/config.yaml,
  built-in superfile/theme/*, and excluded tools
- WCAG AA accessible contrast ratios (>= 4.5:1) for dark (rosepine) & light (rosepine-dawn)
- Theme-mode sync --dry-run drift invariance (0 drift in both dark & light)
- Isolated Kitty (active-theme.conf + SIGUSR1 without remote control sockets),
  Tmux (Prefix u + non-killing reload + RHEL 3.2a guards),
  Neovim (base46-theme + live headless RPC on nvim-managed-*.sock),
  Fish (fish_prompt hook), Fzf, Starship, Bat, Git/Delta, Glow, Television, Superfile, Btop, K9s.
"""

from __future__ import annotations

import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import time
import tomllib
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

try:
    import yaml  # type: ignore
except ImportError:  # pragma: no cover
    yaml = None


REPO_ROOT = Path(__file__).resolve().parent.parent
SYNC_BIN = REPO_ROOT / "bin" / "sync"
THEME_GEN = REPO_ROOT / "tmux" / "scripts" / "theme-gen"
THEME_SWITCH = REPO_ROOT / "tmux" / "scripts" / "theme-switch"


def _relative_luminance(hex_color: str) -> float:
    h = hex_color.lstrip("#")
    if len(h) != 6:
        raise ValueError(f"Expected #RRGGBB color, got {hex_color!r}")
    rgb = [int(h[i : i + 2], 16) / 255.0 for i in (0, 2, 4)]

    def lin(c: float) -> float:
        return c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4

    r, g, b = (lin(c) for c in rgb)
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def _contrast_ratio(fg: str, bg: str) -> float:
    l1 = _relative_luminance(fg)
    l2 = _relative_luminance(bg)
    hi, lo = max(l1, l2), min(l1, l2)
    return (hi + 0.05) / (lo + 0.05)


def _parse_env_file(path: Path) -> dict[str, str]:
    out: dict[str, str] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        k, v = line.split("=", 1)
        out[k.strip()] = v.strip()
    return out


def _parse_tmux_theme(path: Path) -> dict[str, str]:
    opts: dict[str, str] = {}
    pat = re.compile(r'^\s*set\s+-g\s+(\S+)\s+"([^"]*)"')
    for line in path.read_text(encoding="utf-8").splitlines():
        m = pat.match(line)
        if m:
            opts[m.group(1)] = m.group(2)
    return opts


def _parse_tmux_style_pair(style: str) -> tuple[str, str]:
    fg = re.search(r"\bfg=(#[0-9a-fA-F]{6})\b", style)
    bg = re.search(r"\bbg=(#[0-9a-fA-F]{6})\b", style)
    if not fg or not bg:
        raise ValueError(f"Expected fg and bg in tmux style {style!r}")
    return fg.group(1), bg.group(1)


def _parse_kitty_theme(path: Path) -> dict[str, str]:
    out: dict[str, str] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        m = re.match(r"^([a-z_]+)\s+(#[0-9a-fA-F]{6})\s*$", line.strip())
        if m:
            out[m.group(1)] = m.group(2)
    return out


def _parse_btop_theme(path: Path) -> dict[str, str]:
    out: dict[str, str] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        m = re.match(r'^theme\[([^\]]+)\]="(#[0-9a-fA-F]{6})"$', line.strip())
        if m:
            out[m.group(1)] = m.group(2)
    return out


def _isolated_env(base: Path, *, with_mock_pkill: bool = True) -> tuple[dict[str, str], dict[str, Path]]:
    home = base / "home"
    cfg = home / ".config"
    cache = home / ".cache"
    state = home / ".local" / "state"
    tmx = base / "tmx"
    rt = base / "rt"
    for d in (home, cfg, cache, state):
        d.mkdir(parents=True, exist_ok=True, mode=0o755)
    for d in (tmx, rt):
        d.mkdir(parents=True, exist_ok=True, mode=0o700)

    env = os.environ.copy()
    for k in ("TMUX", "TMUX_PANE", "TMUX_ORIGIN_PANE", "TMUX_PLUGIN_MANAGER_PATH",
              "BAT_THEME", "GLOW_STYLE", "STARSHIP_CONFIG", "FZF_DEFAULT_OPTS"):
        env.pop(k, None)

    path_prefix = ""
    mock_bin = base / "mockbin"
    if with_mock_pkill:
        mock_bin.mkdir(parents=True, exist_ok=True)
        pkill_log = base / "pkill.log"
        pkill = mock_bin / "pkill"
        pkill.write_text(
            f"#!/bin/sh\nprintf '%s\\n' \"$*\" >> {str(pkill_log)!r}\nexit 0\n",
            encoding="utf-8",
        )
        os.chmod(pkill, 0o755)
        path_prefix = f"{mock_bin}:"

    env["PATH"] = f"{path_prefix}{env.get('PATH', '/usr/local/bin:/usr/bin:/bin')}"
    env["HOME"] = str(home)
    env["XDG_CONFIG_HOME"] = str(cfg)
    env["XDG_CACHE_HOME"] = str(cache)
    env["XDG_STATE_HOME"] = str(state)
    env["XDG_RUNTIME_DIR"] = str(rt)
    env["TMUX_TMPDIR"] = str(tmx)
    env["TERM"] = "xterm-256color"

    return env, {
        "home": home,
        "cfg": cfg,
        "cache": cache,
        "state": state,
        "tmx": tmx,
        "rt": rt,
        "mock_bin": mock_bin,
        "pkill_log": base / "pkill.log",
    }


def _run_sync(args: list[str], env: dict[str, str]) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(SYNC_BIN), *args],
        cwd=REPO_ROOT,
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
    )


class TestThemeSwitch(unittest.TestCase):
    def test_01_deterministic_theme_gen_and_zero_lazygit(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-tgen-") as td:
            base = Path(td)
            env, paths = _isolated_env(base)
            lg_cfg = paths["cfg"] / "lazygit" / "config.yml"
            lg_cfg.parent.mkdir(parents=True)
            lg_cfg.write_bytes(b"# keep user lazygit untouched\n")

            expected_files = (
                "palette.env",
                "palette.fish",
                "fzf.sh",
                "fzf.fish",
                "starship.toml",
                "delta.gitconfig",
                "glow-style.json",
                "tmux-dark.tmTheme",
                "tmux-light.tmTheme",
                "btop.theme",
                "k9s-skin.yaml",
                "superfile-theme.toml",
                "television-theme.toml",
            )

            theme_cache = paths["cache"] / "aikya" / "theme"
            for variant in ("dark", "light"):
                r1 = subprocess.run([str(THEME_GEN), variant], env=env, capture_output=True, text=True, timeout=15)
                self.assertEqual(r1.returncode, 0, msg=r1.stderr)
                snap1 = {f: (theme_cache / f).read_bytes() for f in expected_files}
                r2 = subprocess.run([str(THEME_GEN), variant], env=env, capture_output=True, text=True, timeout=15)
                self.assertEqual(r2.returncode, 0, msg=r2.stderr)
                snap2 = {f: (theme_cache / f).read_bytes() for f in expected_files}
                self.assertEqual(snap1, snap2, msg=f"Non-deterministic theme-gen output for {variant}")
                self.assertFalse((theme_cache / "lazygit-theme.yml").exists())

                # Validate schemas
                tv = tomllib.loads((theme_cache / "television-theme.toml").read_text(encoding="utf-8"))
                self.assertIn("background", tv)
                self.assertIn("selection_bg", tv)
                spf = tomllib.loads((theme_cache / "superfile-theme.toml").read_text(encoding="utf-8"))
                self.assertEqual(spf["code_syntax_highlight"], "rose-pine" if variant == "dark" else "rose-pine-dawn")
                st = tomllib.loads((theme_cache / "starship.toml").read_text(encoding="utf-8"))
                self.assertEqual(st["palette"], "rose_pine" if variant == "dark" else "rose_pine_dawn")
                glow_obj = json.loads((theme_cache / "glow-style.json").read_text(encoding="utf-8"))
                self.assertTrue(glow_obj["document"]["color"].startswith("#"))
                ET.fromstring((theme_cache / f"tmux-{variant}.tmTheme").read_text(encoding="utf-8"))
                if yaml is not None:
                    k9s_obj = yaml.safe_load((theme_cache / "k9s-skin.yaml").read_text(encoding="utf-8"))
                    self.assertIn("k9s", k9s_obj)

            self.assertEqual(lg_cfg.read_bytes(), b"# keep user lazygit untouched\n")

    def test_02_accessible_wcag_contrast_both_variants(self) -> None:
        def assert_aa(fg: str, bg: str, label: str) -> None:
            ratio = _contrast_ratio(fg, bg)
            self.assertGreaterEqual(
                ratio,
                4.5,
                msg=f"{label}: fg={fg} on bg={bg} ratio={ratio:.2f} < 4.5",
            )

        with tempfile.TemporaryDirectory(prefix="ak-wcag-") as td:
            base = Path(td)
            env, paths = _isolated_env(base)
            theme_cache = paths["cache"] / "aikya" / "theme"

            for variant in ("dark", "light"):
                r = subprocess.run([str(THEME_GEN), variant], env=env, capture_output=True, text=True, timeout=15)
                self.assertEqual(r.returncode, 0, msg=r.stderr)
                pal = _parse_env_file(theme_cache / "palette.env")
                for key in ("FG", "MUTED", "SUBTLE", "ACCENT", "ACCENT2", "ROSE", "SUCCESS", "WARNING", "ERROR", "INFO"):
                    for surface_key in ("BG", "SURFACE", "SURFACE2"):
                        assert_aa(pal[key], pal[surface_key], f"{variant} palette {key}/{surface_key}")

                # television-theme.toml
                tv = tomllib.loads((theme_cache / "television-theme.toml").read_text(encoding="utf-8"))
                for key in (
                    "text_fg",
                    "dimmed_text_fg",
                    "input_text_fg",
                    "result_count_fg",
                    "result_name_fg",
                    "result_line_number_fg",
                    "result_value_fg",
                    "match_fg",
                    "preview_title_fg",
                    "send_to_channel_mode_fg",
                ):
                    assert_aa(tv[key], tv["background"], f"{variant} tv {key}/background")
                for key in ("text_fg", "selection_fg", "match_fg"):
                    assert_aa(tv[key], tv["selection_bg"], f"{variant} tv {key}/selection_bg")
                for fg_k, bg_k in (
                    ("channel_mode_fg", "channel_mode_bg"),
                    ("remote_control_mode_fg", "remote_control_mode_bg"),
                    ("action_picker_mode_fg", "action_picker_mode_bg"),
                ):
                    assert_aa(tv[fg_k], tv[bg_k], f"{variant} tv {fg_k}/{bg_k}")

                # superfile-theme.toml
                spf = tomllib.loads((theme_cache / "superfile-theme.toml").read_text(encoding="utf-8"))
                for key in (
                    "full_screen_fg",
                    "file_panel_fg",
                    "file_panel_top_path",
                    "footer_fg",
                    "sidebar_fg",
                    "sidebar_title",
                    "modal_fg",
                    "help_menu_hotkey",
                    "help_menu_title",
                    "cursor",
                    "correct",
                    "error",
                    "hint",
                    "cancel",
                ):
                    assert_aa(spf[key], spf["full_screen_bg"], f"{variant} superfile {key}/full_screen_bg")
                assert_aa(
                    spf["file_panel_item_selected_fg"],
                    spf["file_panel_item_selected_bg"],
                    f"{variant} superfile file_panel_item_selected",
                )
                assert_aa(
                    spf["sidebar_item_selected_fg"],
                    spf["sidebar_item_selected_bg"],
                    f"{variant} superfile sidebar_item_selected",
                )
                assert_aa(spf["modal_cancel_fg"], spf["modal_cancel_bg"], f"{variant} superfile modal_cancel")
                assert_aa(spf["modal_confirm_fg"], spf["modal_confirm_bg"], f"{variant} superfile modal_confirm")

                # glow-style.json
                glow = json.loads((theme_cache / "glow-style.json").read_text(encoding="utf-8"))
                for sec in ("document", "block_quote", "heading", "h2", "h3", "h4", "h5", "h6", "emph", "strong", "link", "link_text", "image", "image_text"):
                    assert_aa(glow[sec]["color"], pal["BG"], f"{variant} glow {sec}")
                assert_aa(glow["h1"]["color"], glow["h1"]["background_color"], f"{variant} glow h1")
                assert_aa(glow["code"]["color"], glow["code"]["background_color"], f"{variant} glow code")
                err_s = glow["code_block"]["chroma"]["error"]
                assert_aa(err_s["color"], err_s["background_color"], f"{variant} glow code_block.error")

                # btop.theme
                btop = _parse_btop_theme(theme_cache / "btop.theme")
                for key in ("main_fg", "title", "hi_fg", "inactive_fg", "proc_misc"):
                    assert_aa(btop[key], btop["main_bg"], f"{variant} btop {key}/main_bg")
                assert_aa(btop["selected_fg"], btop["selected_bg"], f"{variant} btop selected")

                # delta.gitconfig
                delta_txt = (theme_cache / "delta.gitconfig").read_text(encoding="utf-8")
                for m in re.finditer(r'(?:minus|plus)(?:-emph)?-style\s*=\s*syntax\s+"(#[0-9a-fA-F]{6})"', delta_txt):
                    assert_aa(pal["FG"], m.group(1), f"{variant} delta diff bg {m.group(1)}")
                for m in re.finditer(r'(?:line-numbers-(?:minus|plus|zero)-style|file-style)\s*=\s*(?:bold\s+)?"(#[0-9a-fA-F]{6})"', delta_txt):
                    assert_aa(m.group(1), pal["BG"], f"{variant} delta fg {m.group(1)}")

                # k9s-skin.yaml
                if yaml is not None:
                    k9s = yaml.safe_load((theme_cache / "k9s-skin.yaml").read_text(encoding="utf-8"))["k9s"]
                    body_bg = k9s["body"]["bgColor"]
                    for col in (
                        k9s["body"]["fgColor"],
                        k9s["body"]["logoColor"],
                        k9s["prompt"]["fgColor"],
                        k9s["prompt"]["suggestColor"],
                        k9s["info"]["fgColor"],
                        k9s["info"]["sectionColor"],
                        k9s["title"]["fgColor"],
                        k9s["title"]["highlightColor"],
                        k9s["title"]["counterColor"],
                        k9s["title"]["filterColor"],
                        k9s["views"]["table"]["fgColor"],
                        k9s["views"]["yaml"]["keyColor"],
                        k9s["views"]["yaml"]["colonColor"],
                        k9s["views"]["yaml"]["valueColor"],
                        *k9s["frame"]["status"].values(),
                    ):
                        assert_aa(col, body_bg, f"{variant} k9s on body.bgColor")
                    assert_aa(k9s["dialog"]["fgColor"], k9s["dialog"]["bgColor"], f"{variant} k9s dialog")
                    assert_aa(k9s["dialog"]["labelFgColor"], k9s["dialog"]["bgColor"], f"{variant} k9s dialog label")
                    assert_aa(k9s["dialog"]["buttonFgColor"], k9s["dialog"]["buttonBgColor"], f"{variant} k9s button")
                    assert_aa(k9s["dialog"]["buttonFocusFgColor"], k9s["dialog"]["buttonFocusBgColor"], f"{variant} k9s buttonFocus")
                    assert_aa(k9s["frame"]["crumbs"]["fgColor"], k9s["frame"]["crumbs"]["bgColor"], f"{variant} k9s crumbs")
                    assert_aa(k9s["frame"]["crumbs"]["fgColor"], k9s["frame"]["crumbs"]["activeColor"], f"{variant} k9s crumbs active")
                    assert_aa(k9s["views"]["table"]["header"]["fgColor"], k9s["views"]["table"]["header"]["bgColor"], f"{variant} k9s table header")
                    assert_aa(k9s["views"]["table"]["header"]["sorterColor"], k9s["views"]["table"]["header"]["bgColor"], f"{variant} k9s table sorter")

            # Kitty dark & light
            for kname in ("rosepine-dark.conf", "rosepine-light.conf"):
                kitty = _parse_kitty_theme(REPO_ROOT / "kitty" / kname)
                assert_aa(kitty["foreground"], kitty["background"], f"{kname} fg/bg")
                assert_aa(kitty["selection_foreground"], kitty["selection_background"], f"{kname} selection")
                assert_aa(kitty["active_tab_foreground"], kitty["active_tab_background"], f"{kname} active_tab")
                assert_aa(kitty["inactive_tab_foreground"], kitty["inactive_tab_background"], f"{kname} inactive_tab")

            # Tmux themes (dark.conf & light.conf)
            for tname in ("dark.conf", "light.conf"):
                opts = _parse_tmux_theme(REPO_ROOT / "tmux" / "themes" / tname)
                _, status_bg = _parse_tmux_style_pair(opts["status-style"])
                _, left_bg = _parse_tmux_style_pair(opts["status-left-style"])
                _, right_bg = _parse_tmux_style_pair(opts["status-right-style"])
                for opt in (
                    "status-style",
                    "status-left-style",
                    "status-right-style",
                    "window-status-activity-style",
                    "menu-style",
                    "menu-selected-style",
                    "copy-mode-match-style",
                    "copy-mode-current-match-style",
                    "message-style",
                    "message-command-style",
                    "mode-style",
                ):
                    fg, bg = _parse_tmux_style_pair(opts[opt])
                    assert_aa(fg, bg, f"tmux {tname} {opt}")
                for opt in ("window-status-format", "window-status-current-format"):
                    fg, bg = _parse_tmux_style_pair(opts[opt])
                    assert_aa(fg, bg, f"tmux {tname} {opt}")
                mark_fg = re.search(r"\bfg=(#[0-9a-fA-F]{6})\b", opts["copy-mode-mark-style"])
                self.assertIsNotNone(mark_fg)
                assert mark_fg
                assert_aa(mark_fg.group(1), status_bg, f"tmux {tname} copy-mode-mark-style")

                self.assertIn("status-left", opts)
                self.assertIn("status-right", opts)
                for fg_hex in re.findall(r"#\[[^\]]*fg=(#[0-9a-fA-F]{6})", opts["status-left"]):
                    assert_aa(fg_hex, left_bg, f"tmux {tname} status-left on left_bg")
                    assert_aa(fg_hex, status_bg, f"tmux {tname} status-left on status_bg")
                for fg_hex in re.findall(r"#\[[^\]]*fg=(#[0-9a-fA-F]{6})", opts["status-right"]):
                    assert_aa(fg_hex, right_bg, f"tmux {tname} status-right on right_bg")
                    assert_aa(fg_hex, status_bg, f"tmux {tname} status-right on status_bg")

            # Tmux statusline.conf dark fallback segments
            sl_opts = _parse_tmux_theme(REPO_ROOT / "tmux" / "conf" / "statusline.conf")
            self.assertIn("status-left", sl_opts)
            self.assertIn("status-right", sl_opts)
            for fg_hex in re.findall(r"#\[[^\]]*fg=(#[0-9a-fA-F]{6})", sl_opts["status-left"]):
                assert_aa(fg_hex, "#26233a", "tmux statusline.conf status-left on #26233a")
                assert_aa(fg_hex, "#191724", "tmux statusline.conf status-left on #191724")
            for fg_hex in re.findall(r"#\[[^\]]*fg=(#[0-9a-fA-F]{6})", sl_opts["status-right"]):
                assert_aa(fg_hex, "#191724", "tmux statusline.conf status-right on #191724")

    def test_03_sync_dry_run_drift_invariance_across_dark_and_light(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-drift-") as td:
            base = Path(td)
            env, paths = _isolated_env(base)

            app = _run_sync(["--apply"], env)
            self.assertEqual(app.returncode, 0, msg=app.stderr)

            kitty_conf = (paths["cfg"] / "kitty" / "kitty.conf").read_text(encoding="utf-8")
            self.assertIn("allow_remote_control no", kitty_conf)
            self.assertIn("include active-theme.conf", kitty_conf)
            self.assertNotIn("current-theme.conf", kitty_conf)
            self.assertFalse((paths["cfg"] / "kitty" / "current-theme.conf").exists())

            spf_cfg = tomllib.loads((paths["cfg"] / "superfile" / "config.toml").read_text(encoding="utf-8"))
            self.assertEqual(spf_cfg["theme"], "aikya-active")
            self.assertTrue(spf_cfg["cd_on_quit"])

            bat_cfg = (paths["cfg"] / "bat" / "config").read_text(encoding="utf-8")
            self.assertNotIn("--theme", bat_cfg)

            env_tmux = env.copy()
            env_tmux["TMUX_CONF"] = str(paths["cfg"] / "tmux")

            bad = subprocess.run([str(paths["cfg"] / "tmux" / "scripts" / "theme-switch"), "bogus"], env=env_tmux, capture_output=True, text=True)
            self.assertEqual(bad.returncode, 2)

            for variant in ("light", "dark", "light"):
                sw = subprocess.run(
                    [str(paths["cfg"] / "tmux" / "scripts" / "theme-switch"), variant],
                    env=env_tmux,
                    capture_output=True,
                    text=True,
                    timeout=20,
                )
                self.assertEqual(sw.returncode, 0, msg=sw.stderr)
                dry = _run_sync(["--dry-run"], env)
                self.assertEqual(dry.returncode, 0, msg=dry.stderr)
                self.assertIn("0 create, 0 update", dry.stdout, msg=f"Unexpected drift after theme-switch {variant}:\n{dry.stdout}")
                self.assertIn("0 drift", dry.stdout, msg=f"Unexpected drift after theme-switch {variant}:\n{dry.stdout}")

    def test_04_isolated_kitty_tmux_and_preservation_rules(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-tmx-", ignore_cleanup_errors=True) as td:
            base = Path(td)
            env, paths = _isolated_env(base)
            cfg = paths["cfg"]

            # Pre-populate files that MUST be preserved
            btop_conf = cfg / "btop" / "btop.conf"
            btop_conf.parent.mkdir(parents=True)
            btop_conf.write_text('color_theme = "custom-user-btop"\n', encoding="utf-8")

            k9s_cfg = cfg / "k9s" / "config.yaml"
            k9s_cfg.parent.mkdir(parents=True)
            k9s_cfg.write_text("k9s:\n  ui:\n    skin: my-custom-skin\n", encoding="utf-8")

            spf_builtin = cfg / "superfile" / "theme" / "0x96f.toml"
            spf_builtin.parent.mkdir(parents=True)
            spf_builtin.write_text('code_syntax_highlight = "0x96f"\n', encoding="utf-8")

            lg_cfg = cfg / "lazygit" / "config.yml"
            lg_cfg.parent.mkdir(parents=True)
            lg_cfg.write_text("gui:\n  nerdFontsVersion: '3'\n", encoding="utf-8")

            app = _run_sync(["--apply"], env)
            self.assertEqual(app.returncode, 0, msg=app.stderr)

            sock_name = f"ak_theme_{os.getpid()}"
            tmux_conf = cfg / "tmux" / "tmux.conf"
            env_tmux = env.copy()
            env_tmux["TMUX_CONF"] = str(cfg / "tmux")

            try:
                r_new = subprocess.run(
                    ["tmux", "-L", sock_name, "-f", str(tmux_conf), "new-session", "-d", "-s", "work", "-c", str(base)],
                    env=env_tmux,
                    capture_output=True,
                    text=True,
                    timeout=15,
                )
                self.assertEqual(r_new.returncode, 0, msg=r_new.stderr)

                # Verify Prefix u menu invokes theme-switch
                u_bind = subprocess.run(
                    ["tmux", "-L", sock_name, "list-keys", "-T", "prefix", "u"],
                    env=env_tmux,
                    capture_output=True,
                    text=True,
                    timeout=10,
                )
                self.assertEqual(u_bind.returncode, 0)
                self.assertIn("theme-switch", u_bind.stdout)

                # Run theme-switch light inside the isolated tmux server context
                sw_light = subprocess.run(
                    [
                        "tmux", "-L", sock_name, "run-shell",
                        f"HOME={str(paths['home'])!r} XDG_CONFIG_HOME={str(cfg)!r} "
                        f"XDG_CACHE_HOME={str(paths['cache'])!r} XDG_STATE_HOME={str(paths['state'])!r} "
                        f"PATH={env_tmux['PATH']!r} TMUX_CONF={str(cfg / 'tmux')!r} "
                        f"{str(cfg / 'tmux' / 'scripts' / 'theme-switch')!r} light",
                    ],
                    env=env_tmux,
                    capture_output=True,
                    text=True,
                    timeout=20,
                )
                self.assertEqual(sw_light.returncode, 0, msg=sw_light.stderr)

                # Session survived without restart
                has_sess = subprocess.run(["tmux", "-L", sock_name, "has-session", "-t", "work"], env=env_tmux)
                self.assertEqual(has_sess.returncode, 0)

                st_light = subprocess.run(
                    ["tmux", "-L", sock_name, "show-options", "-gqv", "status-style"],
                    env=env_tmux,
                    capture_output=True,
                    text=True,
                )
                self.assertIn("#faf4ed", st_light.stdout)

                sl_light = subprocess.run(
                    ["tmux", "-L", sock_name, "show-options", "-gqv", "status-left"],
                    env=env_tmux,
                    capture_output=True,
                    text=True,
                )
                sr_light = subprocess.run(
                    ["tmux", "-L", sock_name, "show-options", "-gqv", "status-right"],
                    env=env_tmux,
                    capture_output=True,
                    text=True,
                )
                self.assertIn("#5f4b7a", sl_light.stdout)
                self.assertNotIn("#c4a7e7", sl_light.stdout)
                self.assertNotIn("#6e6a86", sl_light.stdout)
                self.assertIn("#5f4b7a", sr_light.stdout)
                self.assertNotIn("#c4a7e7", sr_light.stdout)
                self.assertNotIn("#6e6a86", sr_light.stdout)

                # Reloading full tmux.conf while light theme is active must preserve light statusline
                re_conf = subprocess.run(
                    ["tmux", "-L", sock_name, "source-file", str(tmux_conf)],
                    env=env_tmux,
                    capture_output=True,
                    text=True,
                    timeout=15,
                )
                self.assertEqual(re_conf.returncode, 0, msg=re_conf.stderr)
                sl_after_reload = subprocess.run(
                    ["tmux", "-L", sock_name, "show-options", "-gqv", "status-left"],
                    env=env_tmux,
                    capture_output=True,
                    text=True,
                )
                self.assertIn("#5f4b7a", sl_after_reload.stdout)
                self.assertNotIn("#c4a7e7", sl_after_reload.stdout)

                # Kitty SIGUSR1 invoked & active-theme updated
                self.assertIn(f"-USR1 -u {os.getuid()} -x kitty", paths["pkill_log"].read_text(encoding="utf-8"))
                self.assertIn("#faf4ed", (cfg / "kitty" / "active-theme.conf").read_text(encoding="utf-8"))

                # Downstream runtime_theme_state files updated to light
                self.assertIn("#faf4ed", (cfg / "television" / "themes" / "aikya-active.toml").read_text(encoding="utf-8"))
                self.assertIn("#faf4ed", (cfg / "superfile" / "theme" / "aikya-active.toml").read_text(encoding="utf-8"))
                self.assertIn("#faf4ed", (cfg / "btop" / "themes" / "aikya-active.theme").read_text(encoding="utf-8"))
                self.assertIn("#faf4ed", (cfg / "k9s" / "skins" / "aikya-active.yaml").read_text(encoding="utf-8"))

                # Preserved files untouched
                self.assertEqual(btop_conf.read_text(encoding="utf-8"), 'color_theme = "custom-user-btop"\n')
                self.assertEqual(k9s_cfg.read_text(encoding="utf-8"), "k9s:\n  ui:\n    skin: my-custom-skin\n")
                self.assertEqual(spf_builtin.read_text(encoding="utf-8"), 'code_syntax_highlight = "0x96f"\n')
                self.assertEqual(lg_cfg.read_text(encoding="utf-8"), "gui:\n  nerdFontsVersion: '3'\n")

                # Switch back to dark via tmux server
                sw_dark = subprocess.run(
                    [
                        "tmux", "-L", sock_name, "run-shell",
                        f"HOME={str(paths['home'])!r} XDG_CONFIG_HOME={str(cfg)!r} "
                        f"XDG_CACHE_HOME={str(paths['cache'])!r} XDG_STATE_HOME={str(paths['state'])!r} "
                        f"PATH={env_tmux['PATH']!r} TMUX_CONF={str(cfg / 'tmux')!r} "
                        f"{str(cfg / 'tmux' / 'scripts' / 'theme-switch')!r} dark",
                    ],
                    env=env_tmux,
                    capture_output=True,
                    text=True,
                    timeout=20,
                )
                self.assertEqual(sw_dark.returncode, 0, msg=sw_dark.stderr)
                st_dark = subprocess.run(
                    ["tmux", "-L", sock_name, "show-options", "-gqv", "status-style"],
                    env=env_tmux,
                    capture_output=True,
                    text=True,
                )
                self.assertIn("#191724", st_dark.stdout)
            finally:
                subprocess.run(["tmux", "-L", sock_name, "kill-server"], env=env_tmux, capture_output=True)

        # Verify RHEL 9 tmux 3.2a version guards in dark.conf & light.conf
        for name in ("dark.conf", "light.conf"):
            txt = (REPO_ROOT / "tmux" / "themes" / name).read_text(encoding="utf-8")
            self.assertIn("#{>=:#{version},3.3}", txt)
            self.assertIn("#{>=:#{version},3.4}", txt)

    def test_05_live_neovim_rpc_and_base46_state_sync(self) -> None:
        if not shutil.which("nvim"):
            self.skipTest("nvim not installed")

        with tempfile.TemporaryDirectory(prefix="ak-nv-") as td:
            base = Path(td)
            env, paths = _isolated_env(base)
            app = _run_sync(["--apply"], env)
            self.assertEqual(app.returncode, 0, msg=app.stderr)

            # Link existing plugin site/mason/treesitter into isolated XDG_DATA_HOME if available
            real_data = Path(
                subprocess.run(
                    ["nvim", "--headless", "-u", "NONE", "-i", "NONE", "+lua io.write(vim.fn.stdpath('data'))", "+qa!"],
                    capture_output=True,
                    text=True,
                    check=True,
                ).stdout.strip()
            )
            nvim_data = paths["home"] / ".local" / "share" / "nvim"
            nvim_data.mkdir(parents=True, exist_ok=True)
            for sub in ("site", "mason", "treesitter"):
                if (real_data / sub).exists():
                    (nvim_data / sub).symlink_to(real_data / sub)
            env["XDG_DATA_HOME"] = str(paths["home"] / ".local" / "share")

            ed_dir = paths["rt"] / "ak" / "ed" / "deadbeef"
            ed_dir.mkdir(parents=True, mode=0o700)
            sock = ed_dir / "nvim-managed-12345678.sock"
            # Also create an unreachable stale socket path to verify resilience
            stale = ed_dir / "nvim-managed-00000000.sock"
            stale.write_text("not-a-socket", encoding="utf-8")

            proc = subprocess.Popen(
                ["nvim", "--headless", "--listen", str(sock)],
                env=env,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.PIPE,
                text=True,
            )
            try:
                for _ in range(60):
                    if sock.exists():
                        break
                    time.sleep(0.1)
                self.assertTrue(sock.exists(), "Managed nvim socket failed to appear")

                query_lua = base / "query.lua"
                query_lua.write_text(
                    'local chan = vim.fn.sockconnect("pipe", arg[1], { rpc = true })\n'
                    'assert(chan > 0)\n'
                    'local res = vim.rpcrequest(chan, "nvim_exec_lua", "return { vim.g.colors_name, vim.o.background }", {})\n'
                    'vim.fn.chanclose(chan)\n'
                    'print(vim.json.encode(res))\n',
                    encoding="utf-8",
                )

                env_tmux = env.copy()
                env_tmux["TMUX_CONF"] = str(paths["cfg"] / "tmux")

                sw_light = subprocess.run(
                    [str(paths["cfg"] / "tmux" / "scripts" / "theme-switch"), "light"],
                    env=env_tmux,
                    capture_output=True,
                    text=True,
                    timeout=20,
                )
                self.assertEqual(sw_light.returncode, 0, msg=sw_light.stderr)
                self.assertEqual((paths["state"] / "nvim" / "base46-theme").read_text(encoding="utf-8").strip(), "rosepine-dawn")

                q_light = subprocess.run(
                    ["nvim", "--headless", "-u", "NONE", "-i", "NONE", "-l", str(query_lua), str(sock)],
                    env=env,
                    capture_output=True,
                    text=True,
                    timeout=10,
                )
                self.assertEqual(q_light.returncode, 0, msg=q_light.stderr)
                self.assertEqual(json.loads(q_light.stdout.strip()), ["base46-rosepine-dawn", "light"])

                sw_dark = subprocess.run(
                    [str(paths["cfg"] / "tmux" / "scripts" / "theme-switch"), "dark"],
                    env=env_tmux,
                    capture_output=True,
                    text=True,
                    timeout=20,
                )
                self.assertEqual(sw_dark.returncode, 0, msg=sw_dark.stderr)
                self.assertEqual((paths["state"] / "nvim" / "base46-theme").read_text(encoding="utf-8").strip(), "rosepine")

                q_dark = subprocess.run(
                    ["nvim", "--headless", "-u", "NONE", "-i", "NONE", "-l", str(query_lua), str(sock)],
                    env=env,
                    capture_output=True,
                    text=True,
                    timeout=10,
                )
                self.assertEqual(q_dark.returncode, 0, msg=q_dark.stderr)
                self.assertEqual(json.loads(q_dark.stdout.strip()), ["base46-rosepine", "dark"])
            finally:
                proc.terminate()
                proc.wait(timeout=5)
                if proc.stderr is not None:
                    proc.stderr.close()

    def test_06_fish_hook_and_downstream_clis(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-cli-", ignore_cleanup_errors=True) as td:
            base = Path(td)
            env, paths = _isolated_env(base)
            app = _run_sync(["--apply"], env)
            self.assertEqual(app.returncode, 0, msg=app.stderr)

            env_tmux = env.copy()
            env_tmux["TMUX_CONF"] = str(paths["cfg"] / "tmux")
            theme_cache = paths["cache"] / "aikya" / "theme"

            # Fish syntax & interactive fish_prompt hook across same-second light/dark switch
            if shutil.which("fish"):
                syn = subprocess.run(
                    ["fish", "-n", str(paths["cfg"] / "fish" / "conf.d" / "aikya-theme.fish"), str(paths["cfg"] / "fish" / "config.fish")],
                    env=env,
                    capture_output=True,
                    text=True,
                )
                self.assertEqual(syn.returncode, 0, msg=syn.stderr)

                sw_l = subprocess.run([str(paths["cfg"] / "tmux" / "scripts" / "theme-switch"), "light"], env=env_tmux, capture_output=True, text=True)
                self.assertEqual(sw_l.returncode, 0, msg=sw_l.stderr)

                f_out = subprocess.run(
                    [
                        "fish", "-i", "-c",
                        "emit fish_prompt; "
                        "printf '\\nTHEME_LIGHT:%s|%s|%s|%s|%s|%s\\n' \"$AIKYA_THEME_VARIANT\" \"$BAT_THEME\" \"$GLOW_STYLE\" \"$STARSHIP_CONFIG\" \"$fish_color_normal\" \"$FZF_DEFAULT_OPTS\"; "
                        f"TMUX_CONF={str(paths['cfg'] / 'tmux')!r} {str(paths['cfg'] / 'tmux' / 'scripts' / 'theme-switch')!r} dark >/dev/null; "
                        "emit fish_prompt; "
                        "printf '\\nTHEME_DARK:%s|%s|%s\\n' \"$AIKYA_THEME_VARIANT\" \"$BAT_THEME\" \"$fish_color_normal\"",
                    ],
                    env=env,
                    capture_output=True,
                    text=True,
                    timeout=20,
                )
                self.assertEqual(f_out.returncode, 0, msg=f_out.stderr)
                light_line = next(ln for ln in f_out.stdout.splitlines() if ln.startswith("THEME_LIGHT:"))
                parts = light_line[len("THEME_LIGHT:") :].split("|")
                self.assertEqual(parts[0], "light")
                self.assertEqual(parts[1], "tmux-light")
                self.assertEqual(parts[2], str(theme_cache / "glow-style.json"))
                self.assertEqual(parts[3], str(theme_cache / "starship.toml"))
                self.assertEqual(parts[4], "575279")
                self.assertIn("#685282", parts[5])

                dark_line = next(ln for ln in f_out.stdout.splitlines() if ln.startswith("THEME_DARK:"))
                dparts = dark_line[len("THEME_DARK:") :].split("|")
                self.assertEqual(dparts, ["dark", "tmux-dark", "e0def4"])

            # Downstream CLI rendering verification (bat, glow, starship, git+delta)
            sw_d = subprocess.run([str(paths["cfg"] / "tmux" / "scripts" / "theme-switch"), "dark"], env=env_tmux, capture_output=True, text=True)
            self.assertEqual(sw_d.returncode, 0, msg=sw_d.stderr)

            sample_md = base / "sample.md"
            sample_md.write_text("# Heading\n\nSome `code` and **bold** text.\n", encoding="utf-8")

            if shutil.which("bat"):
                b_env = env.copy()
                b_env["BAT_CONFIG_PATH"] = str(paths["cfg"] / "bat" / "config")
                for bt in ("tmux-dark", "tmux-light"):
                    b_env["BAT_THEME"] = bt
                    br = subprocess.run(["bat", "--color=always", str(sample_md)], env=b_env, capture_output=True, text=True, timeout=10)
                    self.assertEqual(br.returncode, 0, msg=br.stderr)

            if shutil.which("glow"):
                gr = subprocess.run(
                    ["glow", "-s", str(theme_cache / "glow-style.json"), str(sample_md)],
                    env=env,
                    capture_output=True,
                    text=True,
                    timeout=10,
                )
                self.assertEqual(gr.returncode, 0, msg=gr.stderr)
                self.assertTrue(len(gr.stdout) > 0)

            if shutil.which("starship"):
                s_env = env.copy()
                s_env["STARSHIP_CONFIG"] = str(theme_cache / "starship.toml")
                sr = subprocess.run(["starship", "prompt"], env=s_env, cwd=base, capture_output=True, text=True, timeout=10)
                self.assertEqual(sr.returncode, 0, msg=sr.stderr)

            if shutil.which("delta") and shutil.which("git"):
                f1 = base / "a.txt"
                f2 = base / "b.txt"
                f1.write_text("hello\n", encoding="utf-8")
                f2.write_text("world\n", encoding="utf-8")
                d_proc = subprocess.run(
                    ["git", "-c", f"include.path={theme_cache / 'delta.gitconfig'}", "diff", "--no-index", str(f1), str(f2)],
                    env=env,
                    capture_output=True,
                    text=True,
                    timeout=10,
                )
                # git diff --no-index returns 1 when files differ
                self.assertIn(d_proc.returncode, (0, 1))
                dr = subprocess.run(
                    ["delta", "--light" if False else "--dark"],
                    input=d_proc.stdout,
                    env=env,
                    capture_output=True,
                    text=True,
                    timeout=10,
                )
                self.assertEqual(dr.returncode, 0, msg=dr.stderr)
                # Verify git + delta via managed gitconfig include
                g_out = subprocess.run(
                    ["git", "-c", "core.pager=delta", "-c", f"include.path={theme_cache / 'delta.gitconfig'}", "diff", "--no-index", str(f1), str(f2)],
                    env=env,
                    capture_output=True,
                    text=True,
                    timeout=10,
                )
                self.assertIn(g_out.returncode, (0, 1))


if __name__ == "__main__":
    unittest.main()

#!/usr/bin/env python3
"""Black-box acceptance tests for AIKYA Milestone 06 (Native Git workflow):
- git/gitconfig & git/ignore (delta, difft, init.defaultBranch, rerere, ~/.gitconfig.local include, read-only aliases)
- television/cable/git-*.toml (read-only defaults, worktree differentiation, delta/difft previews, special filenames)
- tmux/scripts/git-workbench & tmux/conf/keymaps-git.conf (Prefix g display-popup, read-only inspection,
  multi-worktree differentiation, zero auto-commit/push/rewrite, explicit confirmation guards, managed nvim routing)
- fish/conf.d/aikya-git.fish (Ctrl-g reclaim, abbreviations, missing-tool safety)
- Zero LazyGit references in managed configs/docs and sync.d/06-git.json completeness

All tmux/nvim tests run strictly isolated under short ak- temp dirs, private TMUX_TMPDIR,
dedicated `-L` socket names, and `env -u TMUX -u TMUX_PANE`.
"""

from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import tempfile
import time
import tomllib
import unittest
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parent.parent
GIT_CONFIG = REPO_ROOT / "git" / "gitconfig"
GIT_IGNORE = REPO_ROOT / "git" / "ignore"
TV_CFG = REPO_ROOT / "television" / "config.toml"
TV_CABLE = REPO_ROOT / "television" / "cable"
TMUX_DIR = REPO_ROOT / "tmux"
TMUX_CONF = TMUX_DIR / "tmux.conf"
GIT_WORKBENCH = TMUX_DIR / "scripts" / "git-workbench"
EDITOR = TMUX_DIR / "scripts" / "editor"
SESSIONIZER = TMUX_DIR / "scripts" / "sessionizer"
KEYMAPS_CONF = TMUX_DIR / "conf" / "keymaps.conf"
KEYMAPS_GIT_CONF = TMUX_DIR / "conf" / "keymaps-git.conf"
FISH_GIT = REPO_ROOT / "fish" / "conf.d" / "aikya-git.fish"
SYNC_GIT_MANIFEST = REPO_ROOT / "sync.d" / "06-git.json"

TV_GIT_CHANNELS = (
    "git-status",
    "git-diff",
    "git-log",
    "git-branch",
    "git-stash",
    "git-worktree",
    "git-repos",
)


def _isolated_env(base: Path) -> dict[str, str]:
    home = base / "h"
    cfg = home / ".config"
    cache = home / ".cache"
    state = home / ".local" / "state"
    tmx = base / "tmx"
    tmp = base / "tmp"
    for d in (home, cfg, cache, state, tmx, tmp):
        d.mkdir(mode=0o700, parents=True, exist_ok=True)

    env = os.environ.copy()
    for var in (
        "TMUX",
        "TMUX_PANE",
        "TMUX_ORIGIN_PANE",
        "SUPERFILE_ORIGIN_PANE",
        "PALETTE_PANE",
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_CONFIG_PARAMETERS",
        "GIT_CONFIG_COUNT",
    ):
        env.pop(var, None)
    env["HOME"] = str(home)
    env["XDG_CONFIG_HOME"] = str(cfg)
    env["XDG_CACHE_HOME"] = str(cache)
    env["XDG_STATE_HOME"] = str(state)
    env["XDG_RUNTIME_DIR"] = str(tmp)
    env["TMPDIR"] = str(tmp)
    env["TMUX_TMPDIR"] = str(tmx)
    env["TMUX_CONF"] = str(TMUX_DIR)
    env["TERM"] = "xterm-256color"
    env["SESSIONIZER_NO_EDITOR"] = "1"
    env["GIT_CONFIG_GLOBAL"] = str(home / ".gitconfig")
    env["GIT_CONFIG_SYSTEM"] = "/dev/null"
    return env


def _git(repo: Path, *args: str, env: dict[str, str] | None = None, check: bool = True) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["git", "-C", str(repo), *args],
        env=env,
        capture_output=True,
        text=True,
        check=check,
        timeout=10,
    )


def _init_repo(repo: Path, env: dict[str, str]) -> None:
    repo.mkdir(parents=True, exist_ok=True)
    subprocess.run(["git", "init", "-b", "main", str(repo)], env=env, capture_output=True, text=True, check=True)
    _git(repo, "config", "user.name", "Aikya Test", env=env)
    _git(repo, "config", "user.email", "aikya-test@example.invalid", env=env)
    _git(repo, "config", "commit.gpgsign", "false", env=env)
    (repo / "tracked.txt").write_text("line1\nline2\n", encoding="utf-8")
    _git(repo, "add", "tracked.txt", env=env)
    _git(repo, "commit", "-m", "initial commit", env=env)


def _repo_snapshot(repo: Path, env: dict[str, str]) -> tuple[str, str, str, str, str]:
    head = _git(repo, "rev-parse", "HEAD", env=env).stdout.strip()
    branches = _git(repo, "for-each-ref", "--format=%(refname)", "refs/heads", env=env).stdout
    stashes = _git(repo, "stash", "list", env=env).stdout
    staged = _git(repo, "diff", "--cached", env=env).stdout
    unstaged = _git(repo, "diff", env=env).stdout
    return (head, branches, stashes, staged, unstaged)


def _run_tv_shell(script: str, cwd: Path, env: dict[str, str]) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["bash", "-c", script],
        cwd=cwd,
        env=env,
        capture_output=True,
        text=True,
        timeout=10,
    )


def _clean_bin_without(dest: Path, excluded: set[str], env_path: str) -> Path:
    """Populate a clean bin directory from PATH entries while hiding excluded tools."""
    dest.mkdir(parents=True, exist_ok=True)
    for raw_dir in env_path.split(os.pathsep):
        if not raw_dir:
            continue
        pdir = Path(raw_dir)
        if not pdir.is_dir():
            continue
        try:
            entries = sorted(pdir.iterdir())
        except OSError:
            continue
        for exe in entries:
            if exe.name in excluded:
                continue
            target = dest / exe.name
            if target.exists() or target.is_symlink():
                continue
            try:
                if exe.is_file() and os.access(exe, os.X_OK):
                    target.symlink_to(exe)
            except OSError:
                pass
    return dest


def _kill_tmux(socket_name: str, env: dict[str, str]) -> None:
    c_env = env.copy()
    c_env.pop("TMUX", None)
    c_env.pop("TMUX_PANE", None)
    subprocess.run(["tmux", "-L", socket_name, "kill-server"], env=c_env, capture_output=True, timeout=5)


def _nvim_list_bufs_over_rpc(sock: Path, env: dict[str, str]) -> list[str]:
    lua = (
        'local sock = arg[1]\n'
        'local ok, chan = pcall(vim.fn.sockconnect, "pipe", sock, { rpc = true })\n'
        'if not ok or chan == 0 then os.exit(1) end\n'
        'local res = vim.rpcrequest(chan, "nvim_exec_lua", [[\n'
        '  local out = {}\n'
        '  for _, b in ipairs(vim.api.nvim_list_bufs()) do\n'
        '    local name = vim.api.nvim_buf_get_name(b)\n'
        '    if name ~= "" then out[#out + 1] = name end\n'
        '  end\n'
        '  return out\n'
        ']], {})\n'
        'vim.fn.chanclose(chan)\n'
        'io.stdout:write(vim.json.encode(res))\n'
    )
    with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False, encoding="utf-8") as tf:
        tf.write(lua)
        script = Path(tf.name)
    try:
        r = subprocess.run(
            ["nvim", "--headless", "-u", "NONE", "-i", "NONE", "-l", str(script), str(sock)],
            env=env,
            capture_output=True,
            text=True,
            check=True,
            timeout=5,
        )
        return json.loads(r.stdout)
    finally:
        script.unlink(missing_ok=True)


class TestGitConfigAndManifest(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = Path(tempfile.mkdtemp(prefix="ak-gitcfg-"))
        self.addCleanup(lambda: shutil.rmtree(self.tmp, ignore_errors=True))
        self.env = _isolated_env(self.tmp)
        home = Path(self.env["HOME"])
        shutil.copy2(GIT_CONFIG, home / ".gitconfig")
        (home / ".config" / "git").mkdir(parents=True, exist_ok=True)
        shutil.copy2(GIT_IGNORE, home / ".config" / "git" / "ignore")

    def test_gitconfig_values_and_local_include(self) -> None:
        home = Path(self.env["HOME"])
        local_cfg = home / ".gitconfig.local"
        local_cfg.write_text("[user]\n\tname = Local Identity\n\temail = local@example.invalid\n", encoding="utf-8")
        local_before = local_cfg.read_text(encoding="utf-8")

        expected = {
            "init.defaultbranch": "main",
            "core.pager": "delta",
            "core.quotepath": "false",
            "interactive.difffilter": "delta --color-only",
            "delta.navigate": "true",
            "delta.side-by-side": "true",
            "delta.line-numbers": "true",
            "merge.conflictstyle": "zdiff3",
            "diff.tool": "difftastic",
            "difftool.prompt": "false",
            "difftool.difftastic.cmd": 'difft "$LOCAL" "$REMOTE"',
            "pager.difftool": "true",
            "rerere.enabled": "true",
            "rerere.autoupdate": "false",
            "pull.ff": "only",
            "rebase.autostash": "false",
            "user.name": "Local Identity",
            "user.email": "local@example.invalid",
        }
        for key, val in expected.items():
            r = subprocess.run(
                ["git", "config", "--get", key],
                env=self.env,
                capture_output=True,
                text=True,
                check=True,
            )
            self.assertEqual(r.stdout.strip(), val, f"unexpected git config for {key}")

        includes = subprocess.run(
            ["git", "config", "--get-all", "include.path"],
            env=self.env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.splitlines()
        self.assertIn("~/.cache/aikya/theme/delta.gitconfig", includes)
        self.assertIn("~/.gitconfig.local", includes)

        # Read-only aliases exist; no destructive/auto-push aliases
        aliases = subprocess.run(
            ["git", "config", "--get-regexp", r"^alias\."],
            env=self.env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        for alias in ("alias.dft ", "alias.dlog ", "alias.dshow ", "alias.st ", "alias.lg ", "alias.wt "):
            self.assertIn(alias, aliases)
        for forbidden in ("push --force", "reset --hard", "commit -am", "rebase"):
            self.assertNotIn(forbidden, aliases.lower())

        self.assertEqual(local_cfg.read_text(encoding="utf-8"), local_before)

    def test_delta_difft_and_ignore_work_in_isolated_repo(self) -> None:
        repo = self.tmp / "repo"
        _init_repo(repo, self.env)
        (repo / "tracked.txt").write_text("line1\nline2 changed\n", encoding="utf-8")
        (repo / "ignored.swp").write_text("swap\n", encoding="utf-8")
        (repo / ".direnv").mkdir()
        (repo / ".direnv" / "cache").write_text("x\n", encoding="utf-8")

        st = _git(repo, "status", "--porcelain", env=self.env).stdout
        self.assertIn(" M tracked.txt", st)
        self.assertNotIn("ignored.swp", st)
        self.assertNotIn(".direnv", st)

        if shutil.which("delta"):
            r_delta = subprocess.run(
                "git -C \"$REPO\" diff --color=always | delta --paging=never",
                shell=True,
                env={**self.env, "REPO": str(repo)},
                capture_output=True,
                text=True,
                check=True,
            )
            plain_delta = re.sub(r"\x1b\[[0-9;]*[A-Za-z]|\x1b\][^\x1b]*\x1b\\", "", r_delta.stdout)
            self.assertIn("line2 changed", plain_delta)

        if shutil.which("difft"):
            r_dft = _git(repo, "--no-pager", "dft", env=self.env)
            self.assertIn("tracked.txt", r_dft.stdout)
            self.assertIn("line2", r_dft.stdout)

    def test_sync_06_manifest_covers_all_ticket06_files(self) -> None:
        data = json.loads(SYNC_GIT_MANIFEST.read_text(encoding="utf-8"))
        self.assertEqual(data["version"], 1)
        self.assertEqual(data["name"], "06-git")
        entries = {item["source"]: item for item in data["files"]}
        expected_sources = {
            "git/gitconfig",
            "git/ignore",
            "tmux/scripts/git-workbench",
            "tmux/conf/keymaps-git.conf",
            "fish/conf.d/aikya-git.fish",
            *(f"television/cable/{ch}.toml" for ch in TV_GIT_CHANNELS),
        }
        self.assertEqual(set(entries), expected_sources)
        for src, item in entries.items():
            p = REPO_ROOT / src
            self.assertTrue(p.is_file() and not p.is_symlink(), f"{src} must be a regular non-symlink file")
            self.assertFalse(Path(item["target"]).is_absolute())


class TestTelevisionGitChannels(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = Path(tempfile.mkdtemp(prefix="ak-tvgit-"))
        self.addCleanup(lambda: shutil.rmtree(self.tmp, ignore_errors=True))
        self.env = _isolated_env(self.tmp)

        self.projects = self.tmp / "projects"
        self.main_wt = self.projects / "demo-main"
        self.linked_wt = self.projects / "demo-feat"
        _init_repo(self.main_wt, self.env)
        _git(self.main_wt, "branch", "feat-wt", env=self.env)
        _git(self.main_wt, "worktree", "add", str(self.linked_wt), "feat-wt", env=self.env)

        # Create staged, unstaged, untracked, and tricky filenames + stash
        (self.main_wt / "stash_file.txt").write_text("stashed\n", encoding="utf-8")
        _git(self.main_wt, "add", "stash_file.txt", env=self.env)
        _git(self.main_wt, "stash", "push", "-m", "wip stash", env=self.env)

        (self.main_wt / "tracked.txt").write_text("line1\nunstaged edit\n", encoding="utf-8")
        (self.main_wt / "staged.txt").write_text("staged v1\n", encoding="utf-8")
        _git(self.main_wt, "add", "staged.txt", env=self.env)
        (self.main_wt / "file with spaces.txt").write_text("space content\n", encoding="utf-8")
        (self.main_wt / "-leading-dash.txt").write_text("dash content\n", encoding="utf-8")
        (self.main_wt / "café.txt").write_text("unicode content\n", encoding="utf-8")

        (self.linked_wt / "tracked.txt").write_text("line1\nlinked worktree change\n", encoding="utf-8")

    def test_channels_valid_toml_and_read_only(self) -> None:
        forbidden = ("reset --hard", "push --force", "push -f", "branch -D", "stash drop", "clean -f", "git commit")
        for ch in TV_GIT_CHANNELS:
            path = TV_CABLE / f"{ch}.toml"
            self.assertTrue(path.is_file(), f"missing {path}")
            raw = path.read_text(encoding="utf-8")
            parsed = tomllib.loads(raw)
            self.assertEqual(parsed["metadata"]["name"], ch)
            self.assertIn("source", parsed)
            self.assertIn("preview", parsed)
            for bad in forbidden:
                self.assertNotIn(bad, raw, f"destructive command '{bad}' found in {path}")

    def test_channels_execute_read_only_and_differentiate_worktrees(self) -> None:
        before_main = _repo_snapshot(self.main_wt, self.env)
        before_wt = _repo_snapshot(self.linked_wt, self.env)

        # 1. git-status source & delta/difft previews + opaque ID resolution (D-03)
        st_cfg = tomllib.loads((TV_CABLE / "git-status.toml").read_text(encoding="utf-8"))
        st_res = _run_tv_shell(st_cfg["source"]["command"], self.main_wt, self.env)
        self.assertEqual(st_res.returncode, 0, st_res.stderr)
        lines = [ln for ln in st_res.stdout.splitlines() if ln.strip()]
        parsed_rows: dict[str, tuple[str, str]] = {}
        for ln in lines:
            parts = ln.split("\t", 2)
            self.assertEqual(len(parts), 3, f"expected 3-column D-03 output, got: {ln!r}")
            row_id, row_xy, row_display_path = parts
            self.assertRegex(row_id, r"^\d+$")
            parsed_rows[row_display_path] = (row_id, row_xy)

        expected_files = ("tracked.txt", "staged.txt", "file with spaces.txt", "-leading-dash.txt", "café.txt")
        for target_file in expected_files:
            self.assertIn(target_file, parsed_rows, f"{target_file} missing from {list(parsed_rows)}")

        # Resolve opaque IDs back to exact NUL-terminated repository paths via aikya-tv
        aikya_tv = REPO_ROOT / "tmux" / "scripts" / "aikya-tv"
        for target_file in ("tracked.txt", "file with spaces.txt", "-leading-dash.txt", "café.txt"):
            row_id, _ = parsed_rows[target_file]
            res_p = subprocess.run(
                [str(aikya_tv), "git-status-resolve", row_id],
                cwd=self.main_wt,
                env=self.env,
                capture_output=True,
                check=True,
            )
            self.assertEqual(res_p.stdout, f"{self.main_wt / target_file}\0".encode("utf-8"))

        for preview_entry in st_cfg["preview"]["command"]:
            for target_file in ("tracked.txt", "file with spaces.txt", "-leading-dash.txt", "café.txt"):
                row_id, _ = parsed_rows[target_file]
                cmd = preview_entry["run"].replace("{split:\\t:0}", row_id)
                pr = _run_tv_shell(cmd, self.main_wt, self.env)
                self.assertEqual(pr.returncode, 0, f"{preview_entry['name']} failed on {target_file}: {pr.stderr}")
                self.assertTrue(pr.stdout.strip(), f"empty preview for {target_file}")

        # 2. git-diff sources & previews
        df_cfg = tomllib.loads((TV_CABLE / "git-diff.toml").read_text(encoding="utf-8"))
        for src in df_cfg["source"]["command"]:
            dr = _run_tv_shell(src["run"], self.main_wt, self.env)
            self.assertEqual(dr.returncode, 0, dr.stderr)
        for preview_entry in df_cfg["preview"]["command"]:
            cmd = preview_entry["run"].replace("{split:\\t:1}", "tracked.txt")
            pr = _run_tv_shell(cmd, self.main_wt, self.env)
            self.assertEqual(pr.returncode, 0, pr.stderr)
            self.assertIn("unstaged edit", pr.stdout)

        # 3. git-log sources & previews
        lg_cfg = tomllib.loads((TV_CABLE / "git-log.toml").read_text(encoding="utf-8"))
        head_hash = _git(self.main_wt, "rev-parse", "--short", "HEAD", env=self.env).stdout.strip()
        for src in lg_cfg["source"]["command"]:
            lr = _run_tv_shell(src["run"], self.main_wt, self.env)
            self.assertEqual(lr.returncode, 0, lr.stderr)
            self.assertIn("initial commit", lr.stdout)
        for preview_entry in lg_cfg["preview"]["command"]:
            cmd = preview_entry["run"].replace("{strip_ansi|split: :0}", head_hash)
            pr = _run_tv_shell(cmd, self.main_wt, self.env)
            self.assertEqual(pr.returncode, 0, pr.stderr)
            self.assertIn("initial commit", pr.stdout)

        # 4. git-branch sources & preview
        br_cfg = tomllib.loads((TV_CABLE / "git-branch.toml").read_text(encoding="utf-8"))
        br_res = _run_tv_shell(br_cfg["source"]["command"][0]["run"], self.main_wt, self.env)
        self.assertEqual(br_res.returncode, 0, br_res.stderr)
        self.assertIn("main", br_res.stdout)
        self.assertIn("feat-wt", br_res.stdout)
        br_prev = _run_tv_shell(br_cfg["preview"]["command"].replace("{split:\\t:1}", "feat-wt"), self.main_wt, self.env)
        self.assertEqual(br_prev.returncode, 0, br_prev.stderr)
        self.assertIn("initial commit", br_prev.stdout)

        # 5. git-stash source & previews
        sh_cfg = tomllib.loads((TV_CABLE / "git-stash.toml").read_text(encoding="utf-8"))
        sh_res = _run_tv_shell(sh_cfg["source"]["command"], self.main_wt, self.env)
        self.assertEqual(sh_res.returncode, 0, sh_res.stderr)
        self.assertIn("stash@{0}", sh_res.stdout)
        for preview_entry in sh_cfg["preview"]["command"]:
            cmd = preview_entry["run"].replace("{split:\\t:0}", "stash@{0}")
            pr = _run_tv_shell(cmd, self.main_wt, self.env)
            self.assertEqual(pr.returncode, 0, pr.stderr)
            self.assertIn("stash_file.txt", pr.stdout)

        # 6. git-worktree source & preview
        wt_cfg = tomllib.loads((TV_CABLE / "git-worktree.toml").read_text(encoding="utf-8"))
        wt_res = _run_tv_shell(wt_cfg["source"]["command"], self.main_wt, self.env)
        self.assertEqual(wt_res.returncode, 0, wt_res.stderr)
        self.assertIn(f"[main]\tmain\t{self.main_wt}", wt_res.stdout)
        self.assertIn(f"[linked]\tfeat-wt\t{self.linked_wt}", wt_res.stdout)
        wt_prev = _run_tv_shell(
            wt_cfg["preview"]["command"]
            .replace("{split:\\t:2}", str(self.linked_wt))
            .replace("{split:\\t:0}", "[linked]")
            .replace("{split:\\t:1}", "feat-wt"),
            self.main_wt,
            self.env,
        )
        self.assertEqual(wt_prev.returncode, 0, wt_prev.stderr)
        self.assertIn("feat-wt", wt_prev.stdout)
        self.assertIn("tracked.txt", wt_prev.stdout)

        # 7. git-repos source & preview
        rp_cfg = tomllib.loads((TV_CABLE / "git-repos.toml").read_text(encoding="utf-8"))
        rp_env = {**self.env, "TMUX_PROJECT_DIRS": str(self.projects)}
        rp_res = _run_tv_shell(rp_cfg["source"]["command"], self.projects, rp_env)
        self.assertEqual(rp_res.returncode, 0, rp_res.stderr)
        self.assertIn(f"[repo]\t{self.main_wt}", rp_res.stdout)
        self.assertIn(f"[worktree]\t{self.linked_wt}", rp_res.stdout)

        # Strictly zero repository mutation across all channel inspections
        self.assertEqual(_repo_snapshot(self.main_wt, self.env), before_main)
        self.assertEqual(_repo_snapshot(self.linked_wt, self.env), before_wt)


class TestGitWorkbenchAndTmuxIntegration(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = Path(tempfile.mkdtemp(prefix="ak-gitwb-"))
        self.addCleanup(lambda: shutil.rmtree(self.tmp, ignore_errors=True))
        self.env = _isolated_env(self.tmp)

        self.main_wt = self.tmp / "repo-main"
        self.linked_wt = self.tmp / "repo-feat"
        _init_repo(self.main_wt, self.env)
        _git(self.main_wt, "branch", "feat-wt", env=self.env)
        _git(self.main_wt, "branch", "to-delete", env=self.env)
        _git(self.main_wt, "worktree", "add", str(self.linked_wt), "feat-wt", env=self.env)

        (self.main_wt / "tracked.txt").write_text("line1\nmain dirty\n", encoding="utf-8")
        (self.main_wt / "file with spaces.txt").write_text("hello spaces\n", encoding="utf-8")
        (self.main_wt / "-leading-dash.txt").write_text("hello dash\n", encoding="utf-8")
        (self.linked_wt / "tracked.txt").write_text("line1\nlinked dirty\n", encoding="utf-8")

    def test_read_only_cli_modes_and_worktree_differentiation(self) -> None:
        before_main = _repo_snapshot(self.main_wt, self.env)
        before_wt = _repo_snapshot(self.linked_wt, self.env)

        for args in (
            ["--dir", str(self.main_wt), "--status"],
            ["--dir", str(self.main_wt), "--diff", "delta"],
            ["--dir", str(self.main_wt), "--diff", "difft"],
            ["--dir", str(self.main_wt), "--log"],
            ["--dir", str(self.main_wt), "--branches"],
            ["--dir", str(self.main_wt), "--worktrees"],
            ["--dir", str(self.main_wt), "--stashes"],
        ):
            r = subprocess.run([str(GIT_WORKBENCH), *args], env=self.env, capture_output=True, text=True, check=True)
            if "--status" in args:
                self.assertIn("branch: main", r.stdout)
                self.assertIn("[main worktree]", r.stdout)
            if "--worktrees" in args:
                self.assertIn("[main]", r.stdout)
                self.assertIn("[linked]", r.stdout)
                self.assertIn(str(self.main_wt), r.stdout)
                self.assertIn(str(self.linked_wt), r.stdout)

        r_wt = subprocess.run(
            [str(GIT_WORKBENCH), "--dir", str(self.linked_wt), "--status"],
            env=self.env,
            capture_output=True,
            text=True,
            check=True,
        )
        self.assertIn("branch: feat-wt", r_wt.stdout)
        self.assertIn("[linked worktree: repo-feat]", r_wt.stdout)

        # Outside a git repository & non-interactive mode exit cleanly without error
        non_git = self.tmp / "non-git"
        non_git.mkdir()
        r_non = subprocess.run(
            [str(GIT_WORKBENCH), "--dir", str(non_git), "--status"],
            env=self.env,
            capture_output=True,
            text=True,
            check=True,
        )
        self.assertIn("Not inside a Git repository", r_non.stdout)

        r_noninteractive = subprocess.run(
            [str(GIT_WORKBENCH), "--dir", str(self.main_wt)],
            env=self.env,
            input="",
            capture_output=True,
            text=True,
            check=True,
        )
        self.assertIn("nothing changed", r_noninteractive.stderr)

        self.assertEqual(_repo_snapshot(self.main_wt, self.env), before_main)
        self.assertEqual(_repo_snapshot(self.linked_wt, self.env), before_wt)

    def test_destructive_actions_require_exact_confirmation(self) -> None:
        # 1. reset-hard rejects empty, wrong, or lowercase confirmation
        for bad_reply in ("", "no\n", "reset\n", "RESETX\n"):
            r = subprocess.run(
                [str(GIT_WORKBENCH), "--dir", str(self.main_wt), "--action", "reset-hard"],
                env=self.env,
                input=bad_reply,
                capture_output=True,
                text=True,
                check=True,
            )
            self.assertIn("Cancelled", r.stderr)
            self.assertIn("main dirty", (self.main_wt / "tracked.txt").read_text(encoding="utf-8"))

        # 2. discard cancels when confirmation != DISCARD (run with a minimal bin dir hiding fzf)
        clean_bin = _clean_bin_without(self.tmp / "clean-bin", {"fzf", "tv"}, self.env["PATH"])
        no_fzf_env = {**self.env, "PATH": str(clean_bin)}

        # Pick item 1 (tracked.txt), then type wrong confirmation "discard"
        r_disc_cancel = subprocess.run(
            [str(GIT_WORKBENCH), "--dir", str(self.main_wt), "--action", "discard"],
            env=no_fzf_env,
            input="1\ndiscard\n",
            capture_output=True,
            text=True,
            check=True,
        )
        self.assertIn("Cancelled", r_disc_cancel.stderr)
        self.assertIn("main dirty", (self.main_wt / "tracked.txt").read_text(encoding="utf-8"))

        # 3. branch-delete refuses active branch and wrong confirmation, accepts exact branch name
        r_del_active = subprocess.run(
            [str(GIT_WORKBENCH), "--dir", str(self.main_wt), "--action", "branch-delete"],
            env=no_fzf_env,
            input="main\n",
            capture_output=True,
            text=True,
            check=True,
        )
        self.assertIn("refusing empty or active branch", r_del_active.stderr)

        r_del_cancel = subprocess.run(
            [str(GIT_WORKBENCH), "--dir", str(self.main_wt), "--action", "branch-delete"],
            env=no_fzf_env,
            input="to-delete\nNOPE\n",
            capture_output=True,
            text=True,
            check=True,
        )
        self.assertIn("Cancelled", r_del_cancel.stderr)
        branches = _git(self.main_wt, "branch", "--list", "to-delete", env=self.env).stdout
        self.assertIn("to-delete", branches)

        # Exact confirmation deletes only the confirmed non-active branch
        subprocess.run(
            [str(GIT_WORKBENCH), "--dir", str(self.main_wt), "--action", "branch-delete"],
            env=no_fzf_env,
            input="to-delete\nto-delete\n",
            capture_output=True,
            text=True,
            check=True,
        )
        branches_after = _git(self.main_wt, "branch", "--list", "to-delete", env=self.env).stdout
        self.assertEqual(branches_after.strip(), "")

        # Exact DISCARD restores tracked.txt
        subprocess.run(
            [str(GIT_WORKBENCH), "--dir", str(self.main_wt), "--action", "discard"],
            env=no_fzf_env,
            input="1\nDISCARD\n",
            capture_output=True,
            text=True,
            check=True,
        )
        self.assertEqual((self.main_wt / "tracked.txt").read_text(encoding="utf-8"), "line1\nline2\n")

        # Exact RESET resets linked worktree
        subprocess.run(
            [str(GIT_WORKBENCH), "--dir", str(self.linked_wt), "--action", "reset-hard"],
            env=self.env,
            input="RESET\n",
            capture_output=True,
            text=True,
            check=True,
        )
        self.assertEqual((self.linked_wt / "tracked.txt").read_text(encoding="utf-8"), "line1\nline2\n")

    def test_tmux_prefix_g_popup_and_managed_nvim_handoff(self) -> None:
        sock_name = f"akgit_{os.getpid()}"
        self.addCleanup(lambda: _kill_tmux(sock_name, self.env))

        subprocess.run(
            [
                "tmux",
                "-L",
                sock_name,
                "-f",
                str(TMUX_CONF),
                "new-session",
                "-d",
                "-s",
                "main-wt",
                "-c",
                str(self.main_wt),
            ],
            env=self.env,
            check=True,
            capture_output=True,
            text=True,
        )
        subprocess.run(
            [
                "tmux",
                "-L",
                sock_name,
                "new-session",
                "-d",
                "-s",
                "linked-wt",
                "-c",
                str(self.linked_wt),
            ],
            env=self.env,
            check=True,
            capture_output=True,
            text=True,
        )

        # Prefix g uses display-popup and targets git-workbench (popup-test.sh contract)
        key_g = subprocess.run(
            ["tmux", "-L", sock_name, "list-keys", "-T", "prefix", "g"],
            env=self.env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        self.assertIn("display-popup", key_g)
        self.assertIn("git-workbench", key_g)
        self.assertIn("TMUX_ORIGIN_PANE=#{pane_id}", key_g)
        self.assertNotIn("lazygit", key_g.lower())

        # Start managed Neovim in main-wt only and verify open_in_editor routing with special filenames
        info_main = subprocess.run(
            ["tmux", "-L", sock_name, "display-message", "-p", "-t", "=main-wt:", "#{socket_path}|#{pid}|#{pane_id}"],
            env=self.env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()
        srv_sock, srv_pid, main_pane = info_main.split("|")
        tmux_env = {**self.env, "TMUX": f"{srv_sock},{srv_pid},0", "TMUX_PANE": main_pane}

        subprocess.run(
            [str(EDITOR), "--create", "--pane", main_pane, "--", str(self.main_wt / "tracked.txt")],
            env=tmux_env,
            check=True,
            capture_output=True,
            text=True,
            timeout=15,
        )
        time.sleep(0.3)

        # Invoke git-workbench's open_in_editor via a controlled channel/editor call on special filenames
        subprocess.run(
            [
                "bash",
                "-c",
                f'TMUX_ORIGIN_PANE="{main_pane}" "{EDITOR}" --focus --pane "{main_pane}" -- '
                f'"{self.main_wt}/file with spaces.txt" "{self.main_wt}/-leading-dash.txt"',
            ],
            env=tmux_env,
            check=True,
            capture_output=True,
            text=True,
            timeout=10,
        )
        time.sleep(0.2)

        ed_socks = list((Path(self.env["XDG_RUNTIME_DIR"]) / "ak" / "ed").glob("*/nvim-managed-*.sock"))
        self.assertEqual(len(ed_socks), 1, f"expected 1 managed nvim socket, got {ed_socks}")
        bufs = _nvim_list_bufs_over_rpc(ed_socks[0], self.env)
        self.assertIn(str((self.main_wt / "file with spaces.txt").resolve()), bufs)
        self.assertIn(str((self.main_wt / "-leading-dash.txt").resolve()), bufs)

        # Ensure linked-wt session never got polluted with main-wt's editor window
        wins_linked = subprocess.run(
            ["tmux", "-L", sock_name, "list-windows", "-t", "=linked-wt", "-F", "#{window_name}"],
            env=self.env,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.splitlines()
        self.assertNotIn("edit", wins_linked)

    def test_fzf_preview_uses_sh_and_safe_repo_root_env(self) -> None:
        evil_repo = self.tmp / "repo$(touch pwned_marker)"
        _init_repo(evil_repo, self.env)
        (evil_repo / "tracked.txt").write_text("line1\nevil preview edit\n", encoding="utf-8")

        stub_bin = _clean_bin_without(self.tmp / "fzf-stub-bin", {"fzf", "tv"}, self.env["PATH"])

        log_path = self.tmp / "fzf_calls.json"
        fzf_stub = stub_bin / "fzf"
        fzf_stub.write_text(
            "#!/usr/bin/env python3\n"
            "import json, os, shlex, subprocess, sys\n"
            "from pathlib import Path\n"
            f"log_path = Path({str(log_path)!r})\n"
            "args = sys.argv[1:]\n"
            "read0 = '--read0' in args\n"
            "raw = sys.stdin.buffer.read()\n"
            "sep = b'\\x00' if read0 else b'\\n'\n"
            "items = [x.decode('utf-8', 'replace') for x in raw.split(sep) if x]\n"
            "preview = ''\n"
            "for i, a in enumerate(args):\n"
            "    if a.startswith('--preview='):\n"
            "        preview = a.split('=', 1)[1]\n"
            "    elif a == '--preview' and i + 1 < len(args):\n"
            "        preview = args[i + 1]\n"
            "first = items[0] if items else ''\n"
            "field2 = first.split('\\t', 1)[1] if '\\t' in first else first\n"
            "cmd = preview.replace('{2}', shlex.quote(field2)).replace('{}', shlex.quote(first))\n"
            "shell = os.environ.get('SHELL', '/bin/sh')\n"
            "pr = subprocess.run([shell, '-c', cmd], capture_output=True, text=True)\n"
            "records = json.loads(log_path.read_text()) if log_path.exists() else []\n"
            "records.append({\n"
            "    'shell': shell,\n"
            "    'aikya_repo_root': os.environ.get('AIKYA_REPO_ROOT'),\n"
            "    'preview': preview,\n"
            "    'preview_rc': pr.returncode,\n"
            "    'preview_stdout': pr.stdout,\n"
            "    'preview_stderr': pr.stderr,\n"
            "})\n"
            "log_path.write_text(json.dumps(records))\n",
            encoding="utf-8",
        )
        os.chmod(fzf_stub, 0o755)

        fish_env = {**self.env, "PATH": str(stub_bin), "SHELL": shutil.which("fish") or "/usr/bin/fish"}
        fish_env.pop("BAT_THEME", None)

        for action in ("status", "stage"):
            r = subprocess.run(
                [str(GIT_WORKBENCH), "--dir", str(evil_repo), "--action", action],
                cwd=self.tmp,
                env=fish_env,
                capture_output=True,
                text=True,
                timeout=10,
            )
            self.assertEqual(r.returncode, 0, msg=f"action={action} stderr={r.stderr}")

        self.assertFalse((self.tmp / "pwned_marker").exists(), "Command substitution in repo_root executed!")
        self.assertFalse((evil_repo / "pwned_marker").exists(), "Command substitution in repo_root executed!")

        calls = json.loads(log_path.read_text(encoding="utf-8"))
        self.assertEqual(len(calls), 2, f"Expected fzf calls for status and stage, got {calls}")
        for call in calls:
            self.assertEqual(call["shell"], "/bin/sh", f"fzf preview must run with SHELL=/bin/sh: {call}")
            self.assertEqual(call["aikya_repo_root"], str(evil_repo.resolve()))
            self.assertEqual(call["preview_rc"], 0, f"preview failed: {call}")
            self.assertEqual(call["preview_stderr"], "", f"unexpected preview stderr: {call}")
            self.assertTrue(call["preview_stdout"].strip(), f"empty preview stdout: {call}")

    def test_git_workbench_stage_preserves_quoted_and_newline_filenames(self) -> None:
        """Regression test: pick_repo_files must use git -z so C-quoted/newline filenames stage cleanly."""
        repo = self.tmp / "nasty-repo"
        _init_repo(repo, self.env)
        nasty_names = [
            '"; touch PWN; #',
            "embedded\nnewline.md",
            "trailing_newline.md\n",
        ]
        for name in nasty_names:
            (repo / name).write_text("payload\n", encoding="utf-8")

        stub_bin = _clean_bin_without(self.tmp / "stage-stub-bin", {"fzf", "tv"}, self.env["PATH"])
        fzf_stub = stub_bin / "fzf"
        fzf_stub.write_text("#!/bin/sh\nexec cat\n", encoding="utf-8")
        os.chmod(fzf_stub, 0o755)

        stub_env = {**self.env, "PATH": str(stub_bin)}
        r = subprocess.run(
            [str(GIT_WORKBENCH), "--dir", str(repo), "--action", "stage"],
            cwd=self.tmp,
            env=stub_env,
            capture_output=True,
            text=True,
            timeout=10,
        )
        self.assertEqual(r.returncode, 0, msg=f"stage failed: {r.stderr}")
        self.assertNotIn("did not match any files", r.stderr)
        staged_raw = subprocess.check_output(
            ["git", "-C", str(repo), "diff", "--cached", "--name-only", "-z"],
            env=stub_env,
        )
        staged_names = [x.decode("utf-8") for x in staged_raw.split(b"\x00") if x]
        for name in nasty_names:
            self.assertIn(name, staged_names, f"Missing staged file {name!r}; got {staged_names!r}")


class TestFishNeovimAndZeroLazyGit(unittest.TestCase):
    def test_fish_aikya_git_syntax_bindings_and_abbrs(self) -> None:
        subprocess.run(["fish", "-n", str(FISH_GIT)], check=True, capture_output=True, text=True)

        with tempfile.TemporaryDirectory(prefix="ak-fishgit-") as tmp:
            env = _isolated_env(Path(tmp))
            probe = (
                f"source {str(FISH_GIT)!r}; "
                "echo 'BIND_DEF='(bind -M default \\cg); "
                "echo 'BIND_INS='(bind -M insert \\cg); "
                "echo 'ABBR_GSTAT='(abbr --show | grep -F 'gstat' || true); "
                "echo 'ABBR_GDFT='(abbr --show | grep -F 'gdft' || true); "
                "echo 'ABBR_TVGS='(abbr --show | grep -F 'tvgs' || true)"
            )
            r = subprocess.run(
                ["fish", "-i", "-c", probe],
                env=env,
                capture_output=True,
                text=True,
                timeout=10,
            )
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertIn("aikya_git_workbench", r.stdout)
            self.assertIn("gstat", r.stdout)
            if shutil.which("difft"):
                self.assertIn("gdft", r.stdout)
            if shutil.which("tv"):
                self.assertIn("tvgs", r.stdout)

    def test_zero_lazygit_across_ticket06_and_managed_configs(self) -> None:
        # Exclude sync.d/00-core.json preserve list (which explicitly preserves unmanaged ~/.config/lazygit/*)
        # and comments explaining "reclaimed from LazyGit".
        files_to_check = [
            KEYMAPS_CONF,
            REPO_ROOT / "fish" / "config.fish",
            REPO_ROOT / "nvim" / "lua" / "plugins" / "git.lua",
            REPO_ROOT / "nvim" / "lua" / "plugins" / "navigation.lua",
            REPO_ROOT / "nvim" / "docs" / "architecture.md",
            REPO_ROOT / "nvim" / "docs" / "dependencies.md",
            REPO_ROOT / "nvim" / "docs" / "keybindings.md",
            REPO_ROOT / "git" / "gitconfig",
            REPO_ROOT / "git" / "ignore",
            SYNC_GIT_MANIFEST,
            *(TV_CABLE / f"{ch}.toml" for ch in TV_GIT_CHANNELS),
        ]
        for path in files_to_check:
            txt = path.read_text(encoding="utf-8")
            self.assertNotRegex(
                txt,
                re.compile(r"lazygit", re.IGNORECASE),
                f"unexpected LazyGit reference in {path.relative_to(REPO_ROOT)}",
            )

        # In files that have a comment noting reclamation from LazyGit, ensure no non-comment executable reference exists
        for path in (KEYMAPS_GIT_CONF, FISH_GIT):
            non_comment = "\n".join(
                ln for ln in path.read_text(encoding="utf-8").splitlines() if not ln.lstrip().startswith("#")
            )
            self.assertNotRegex(non_comment, re.compile(r"lazygit", re.IGNORECASE), f"active LazyGit reference in {path}")

        # Verify Snacks git pickers replaced LazyGit in navigation.lua
        nav_txt = (REPO_ROOT / "nvim" / "lua" / "plugins" / "navigation.lua").read_text(encoding="utf-8")
        self.assertIn('git_picker("git_status")', nav_txt)
        self.assertIn('git_picker("git_log")', nav_txt)
        self.assertIn('git_picker("git_log_file")', nav_txt)


if __name__ == "__main__":
    unittest.main()

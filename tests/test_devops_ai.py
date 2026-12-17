#!/usr/bin/env python3
"""Black-box acceptance tests for AIKYA Milestone 09:
- Exclusions (zero lazygit, gitui, rex, rune, tuios, nushell) & sync.d/09-devops.json
- tmux/scripts/app-launcher tool exposure, read-only defaults, context display & missing-tool fallback
- television/cable/{containers,k8s,systemd,journals,ssh-hosts,api-db,net-diag}.toml read-only defaults & graceful degradation
- ssh-hosts.toml & ssh-window parsing safety (rejects -, +, *, ?, !, option injection)
- tmux/scripts/ai-launch project-scoped Tmux launches & sanitized $XDG_RUNTIME_DIR capture without mutating AI CLI configs
- fish/conf.d/aikya-devops.fish syntax, non-conflicting abbreviations, read-only wrappers, and graceful degradation

All tests run strictly isolated under temporary HOME/XDG/TMUX_TMPDIR/XDG_RUNTIME_DIR
directories with private tmux -L sockets cleaned up in addCleanup.
"""

from __future__ import annotations

import hashlib
import json
import os
import pty
import re
import shutil
import stat
import subprocess
import tempfile
import time
import tomllib
import unittest
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parent.parent
TMUX_DIR = REPO_ROOT / "tmux"
TMUX_CONF = TMUX_DIR / "tmux.conf"
APP_LAUNCHER = TMUX_DIR / "scripts" / "app-launcher"
AI_LAUNCH = TMUX_DIR / "scripts" / "ai-launch"
SSH_WINDOW = TMUX_DIR / "ssh-window"
FISH_DEVOPS = REPO_ROOT / "fish" / "conf.d" / "aikya-devops.fish"
FISH_CONFIG = REPO_ROOT / "fish" / "config.fish"
SYNC_BIN = REPO_ROOT / "bin" / "sync"
SYNC_FRAG = REPO_ROOT / "sync.d" / "09-devops.json"

CABLE_NAMES = (
    "containers",
    "k8s",
    "systemd",
    "journals",
    "ssh-hosts",
    "api-db",
    "net-diag",
)
CABLE_PATHS = [REPO_ROOT / "television" / "cable" / f"{name}.toml" for name in CABLE_NAMES]


def _isolated_env(base: Path) -> dict[str, str]:
    home = base / "h"
    cfg = home / ".config"
    cache = home / ".cache"
    state = home / ".local" / "state"
    data = home / ".local" / "share"
    run = base / "run"
    tmx = base / "tmx"
    tmp = base / "tmp"
    for d in (home, cfg, cache, state, data, run, tmx, tmp):
        d.mkdir(mode=0o700, parents=True, exist_ok=True)

    env = os.environ.copy()
    env.pop("TMUX", None)
    env.pop("TMUX_PANE", None)
    env.pop("TMUX_ORIGIN_PANE", None)
    env["HOME"] = str(home)
    env["XDG_CONFIG_HOME"] = str(cfg)
    env["XDG_CACHE_HOME"] = str(cache)
    env["XDG_STATE_HOME"] = str(state)
    env["XDG_DATA_HOME"] = str(data)
    env["XDG_RUNTIME_DIR"] = str(run)
    env["TMPDIR"] = str(tmp)
    env["TMUX_TMPDIR"] = str(tmx)
    env["TMUX_CONF"] = str(TMUX_DIR)
    env["TERM"] = "xterm-256color"
    return env


def _kill_tmux(tmx_dir: Path, sock: str, env: dict[str, str]) -> None:
    c_env = env.copy()
    c_env.pop("TMUX", None)
    c_env.pop("TMUX_PANE", None)
    assert c_env.get("TMUX_TMPDIR") == str(tmx_dir)
    assert sock.startswith("ak-")
    subprocess.run(
        ["tmux", "-L", sock, "kill-server"],
        env=c_env,
        capture_output=True,
        timeout=5,
    )


def _make_min_bin(base: Path, tools: tuple[str, ...]) -> Path:
    min_bin = base / f"minbin-{len(list(base.glob('minbin-*')))}"
    min_bin.mkdir(parents=True, exist_ok=True)
    for tool in tools:
        src = shutil.which(tool)
        if src:
            dst = min_bin / tool
            if not dst.exists():
                dst.symlink_to(src)
    return min_bin


def _write_exec(path: Path, body: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(body, encoding="utf-8")
    path.chmod(0o755)


def _sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def _source_commands(doc: dict) -> list[str]:
    cmd = doc["source"]["command"]
    if isinstance(cmd, str):
        return [cmd]
    if isinstance(cmd, list):
        out: list[str] = []
        for item in cmd:
            if isinstance(item, dict) and "run" in item:
                out.append(item["run"])
            elif isinstance(item, str):
                out.append(item)
        return out
    raise AssertionError(f"unexpected source.command type: {type(cmd)}")


def _run_preview(preview_cmd: str, fields: list[str], env: dict[str, str], cwd: Path | None = None) -> subprocess.CompletedProcess[str]:
    rendered = preview_cmd
    if len(fields) == 1 and "{}" in rendered:
        rendered = rendered.replace("'{}'", repr(fields[0])).replace("{}", fields[0])
    for idx, val in enumerate(fields):
        rendered = rendered.replace(f"{{split:\\t:{idx}}}", val)
    return subprocess.run(
        ["sh", "-c", rendered],
        cwd=cwd,
        env=env,
        capture_output=True,
        text=True,
        timeout=10,
    )


class TestDevopsManifestsAndExclusions(unittest.TestCase):
    def test_01_exclusions_toml_and_sync_manifest(self) -> None:
        excluded_re = re.compile(r"\b(lazygit|gitui|rex|rune|tuios|nushell)\b", re.IGNORECASE)
        managed_files = [
            APP_LAUNCHER,
            AI_LAUNCH,
            FISH_DEVOPS,
            SYNC_FRAG,
            *CABLE_PATHS,
        ]
        for path in managed_files:
            self.assertTrue(path.is_file(), f"Missing Ticket 09 artifact: {path}")
            text = path.read_text(encoding="utf-8")
            m = excluded_re.search(text)
            self.assertIsNone(m, f"Excluded tool reference {m.group(0) if m else ''} found in {path}")

        for cable in CABLE_PATHS:
            doc = tomllib.loads(cable.read_text(encoding="utf-8"))
            self.assertEqual(doc["metadata"]["name"], cable.stem)

        manifest = json.loads(SYNC_FRAG.read_text(encoding="utf-8"))
        self.assertEqual(manifest.get("version"), 1)
        declared_sources = {entry["source"] for entry in manifest["files"]}
        expected_sources = {
            "television/cable/api-db.toml",
            "television/cable/containers.toml",
            "television/cable/journals.toml",
            "television/cable/k8s.toml",
            "television/cable/net-diag.toml",
            "television/cable/ssh-hosts.toml",
            "television/cable/systemd.toml",
            "tmux/scripts/ai-launch",
            "fish/conf.d/aikya-devops.fish",
        }
        self.assertEqual(declared_sources, expected_sources)
        for entry in manifest["files"]:
            self.assertTrue((REPO_ROOT / entry["source"]).is_file(), f"Missing source: {entry['source']}")

        # app-launcher is covered by 00-core.json
        core_manifest = json.loads((REPO_ROOT / "sync.d" / "00-core.json").read_text(encoding="utf-8"))
        self.assertIn("tmux/scripts/app-launcher", {e["source"] for e in core_manifest["files"]})

        # Verify sync --dry-run loads all sync.d/*.json cleanly with isolated HOME
        with tempfile.TemporaryDirectory(prefix="ak-sync-09-") as td:
            env = _isolated_env(Path(td))
            r = subprocess.run(
                ["python3", str(SYNC_BIN), "--dry-run", "--home", env["HOME"]],
                env=env,
                capture_output=True,
                text=True,
                timeout=15,
            )
            self.assertEqual(r.returncode, 0, msg=f"stderr={r.stderr}\nstdout={r.stdout}")
            self.assertIn("aikya-devops.fish", r.stdout)
            self.assertIn("ai-launch", r.stdout)


class TestAppLauncherAndMissingTools(unittest.TestCase):
    def test_02_app_launcher_restricted_path_and_readonly_launches(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-apps-") as td:
            base = Path(td)
            env = _isolated_env(base)

            # 1. Restricted PATH with no supported DevOps/AI/monitoring apps
            empty_bin = _make_min_bin(base, ("bash", "sh", "dirname", "pwd", "cat", "printf", "cut"))
            min_env = env.copy()
            min_env["PATH"] = str(empty_bin)
            r_empty = subprocess.run(
                [str(APP_LAUNCHER), "--list"],
                env=min_env,
                capture_output=True,
                text=True,
                timeout=10,
            )
            self.assertEqual(r_empty.returncode, 0, msg=r_empty.stderr)
            self.assertIn("no supported apps found", r_empty.stderr)
            self.assertEqual(r_empty.stdout.strip(), "")

            # 2. Populated mock PATH with verified DevOps, API/DB, monitoring, and AI tools
            mock_bin = _make_min_bin(base, ("bash", "sh", "dirname", "pwd", "cat", "printf", "cut", "tr", "head", "grep"))
            invoked_log = base / "invoked.log"
            for tool in ("btop", "btm", "k9s", "lazydocker", "lazyjournal", "posting", "atac", "harlequin", "gping", "trip", "glow", "tldr", "ssh", "opencode", "agy", "codex"):
                _write_exec(
                    mock_bin / tool,
                    f"#!/bin/sh\nprintf '%s:%s\\n' '{tool}' \"$*\" >> '{invoked_log}'\nexit 0\n",
                )
            _write_exec(
                mock_bin / "kubectl",
                "#!/bin/sh\ncase \"$1 $2\" in\n  'config current-context') echo 'prod-eu-west' ;;\n  'config view') echo 'payments' ;;\nesac\n",
            )
            pop_env = env.copy()
            pop_env["PATH"] = str(mock_bin)
            r_list = subprocess.run(
                [str(APP_LAUNCHER), "--list"],
                env=pop_env,
                capture_output=True,
                text=True,
                timeout=10,
            )
            self.assertEqual(r_list.returncode, 0, msg=r_list.stderr)
            keys = {ln.split("\t")[1] for ln in r_list.stdout.splitlines() if ln.strip()}
            for expected in ("btop", "btm", "k9s", "lazydocker", "lazyjournal", "ssh-window", "posting", "atac", "harlequin", "gping", "trip", "glow", "tldr", "opencode", "agy", "codex"):
                self.assertIn(expected, keys)
            self.assertNotIn("lazygit", keys)
            self.assertNotIn("gitui", keys)

            # Non-interactive invocation without --list degrades cleanly
            r_non_tty = subprocess.run(
                [str(APP_LAUNCHER)],
                env=pop_env,
                capture_output=True,
                text=True,
                timeout=10,
            )
            self.assertEqual(r_non_tty.returncode, 0)

            # 3. Interactive PTY selection via mock fzf verifies k9s --readonly + visible context
            _write_exec(
                mock_bin / "fzf",
                "#!/bin/sh\ngrep '\tk9s\t' | head -n1\n",
            )
            master_fd, slave_fd = pty.openpty()
            try:
                proc = subprocess.Popen(
                    [str(APP_LAUNCHER), str(base)],
                    stdin=slave_fd,
                    stdout=slave_fd,
                    stderr=slave_fd,
                    env=pop_env,
                    close_fds=True,
                )
                os.close(slave_fd)
                os.write(master_fd, b"\n")
                out_chunks: list[bytes] = []
                deadline = time.monotonic() + 8.0
                while time.monotonic() < deadline:
                    if proc.poll() is not None:
                        break
                    try:
                        chunk = os.read(master_fd, 4096)
                        if chunk:
                            out_chunks.append(chunk)
                    except OSError:
                        break
                proc.wait(timeout=5)
                while True:
                    try:
                        chunk = os.read(master_fd, 4096)
                        if not chunk:
                            break
                        out_chunks.append(chunk)
                    except OSError:
                        break
                pty_out = b"".join(out_chunks).decode("utf-8", errors="replace")
            finally:
                os.close(master_fd)

            self.assertEqual(proc.returncode, 0, msg=pty_out)
            self.assertIn("prod-eu-west", pty_out)
            self.assertIn("payments", pty_out)
            self.assertIn("k9s --readonly", pty_out)
            log_text = invoked_log.read_text(encoding="utf-8")
            self.assertIn("k9s:--readonly", log_text)

            # 4. Interactive PTY selection of harlequin enforces --read-only
            invoked_log.unlink()
            _write_exec(
                mock_bin / "fzf",
                "#!/bin/sh\ngrep '\tharlequin\t' | head -n1\n",
            )
            master_fd, slave_fd = pty.openpty()
            try:
                proc = subprocess.Popen(
                    [str(APP_LAUNCHER), str(base)],
                    stdin=slave_fd,
                    stdout=slave_fd,
                    stderr=slave_fd,
                    env=pop_env,
                    close_fds=True,
                )
                os.close(slave_fd)
                proc.wait(timeout=5)
                pty_out = b""
                while True:
                    try:
                        chunk = os.read(master_fd, 4096)
                        if not chunk:
                            break
                        pty_out += chunk
                    except OSError:
                        break
            finally:
                os.close(master_fd)
            self.assertEqual(proc.returncode, 0)
            self.assertIn("harlequin:--read-only", invoked_log.read_text(encoding="utf-8"))


class TestTelevisionDevopsCables(unittest.TestCase):
    def test_03_missing_utilities_graceful_degradation_across_cables(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-tv-miss-") as td:
            base = Path(td)
            env = _isolated_env(base)
            # Provide only minimal POSIX utilities; omit podman, docker, kubectl, oc,
            # helm, systemctl, journalctl, lazyjournal, posting, atac, harlequin, xh,
            # sqlite3, duckdb, ip, ss, doggo, gping, trip, mtr, bandwhich, fd, bat.
            min_bin = _make_min_bin(base, ("sh", "printf", "awk", "sed", "sort", "grep", "head", "tail", "tr", "find", "ls"))
            min_env = env.copy()
            min_env["PATH"] = str(min_bin)

            for cable in CABLE_PATHS:
                if cable.stem == "ssh-hosts":
                    continue
                doc = tomllib.loads(cable.read_text(encoding="utf-8"))
                for idx, cmd in enumerate(_source_commands(doc)):
                    r = subprocess.run(
                        ["sh", "-c", cmd],
                        cwd=base,
                        env=min_env,
                        capture_output=True,
                        text=True,
                        timeout=10,
                    )
                    self.assertEqual(
                        r.returncode,
                        0,
                        msg=f"{cable.name} source[{idx}] failed under restricted PATH: {r.stderr}",
                    )
                    if not (cable.stem == "api-db" and idx == 1):
                        self.assertTrue(
                            r.stdout.strip(),
                            msg=f"{cable.name} source[{idx}] produced empty fallback output",
                        )

                # Also verify preview command degrades gracefully on an info/missing row
                preview_cmd = doc["preview"]["command"]
                r_prev = _run_preview(preview_cmd, ["info", "-", "-", "unavailable"], min_env, cwd=base)
                self.assertEqual(r_prev.returncode, 0, msg=f"{cable.name} preview failed: {r_prev.stderr}")

    def test_04_readonly_default_inspection_for_k8s_containers_api_db_netdiag(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-tv-ro-") as td:
            base = Path(td)
            env = _isolated_env(base)
            mock_bin = _make_min_bin(base, ("sh", "printf", "awk", "sed", "sort", "grep", "head", "tail", "tr", "find", "ls", "file"))
            cmd_log = base / "cmds.log"

            # Mock kubectl + helm + podman recording every invocation
            _write_exec(
                mock_bin / "kubectl",
                f"""#!/bin/sh
printf 'kubectl:%s\\n' "$*" >> '{cmd_log}'
case "$1" in
  config)
    case "$2" in
      current-context) echo "staging-cluster" ;;
      view) echo "checkout" ;;
      get-contexts)
        if [ "$3" = "-o" ]; then
          printf 'staging-cluster\\nprod-cluster\\n'
        else
          echo "CURRENT   NAME              CLUSTER"
          echo "*         staging-cluster   staging"
        fi ;;
    esac ;;
  get)
    case "$2" in
      pods) printf 'checkout\\tapi-0\\t1/1\\tRunning\\t0\\t2d\\n' ;;
      deployments) printf 'checkout\\tapi\\t1/1\\t1\\t1\\t2d\\n' ;;
      services) printf 'checkout\\tapi-svc\\tClusterIP\\t10.0.0.10\\t<none>\\t80/TCP\\n' ;;
    esac ;;
  describe) echo "Name: api-0" ;;
  logs) echo "ready to serve" ;;
esac
""",
            )
            _write_exec(
                mock_bin / "helm",
                f"""#!/bin/sh
printf 'helm:%s\\n' "$*" >> '{cmd_log}'
case "$1" in
  list)
    if [ "$3" = "--short" ]; then echo "ingress"; else printf 'NAME\\tNAMESPACE\\tREVISION\\tUPDATED\\tSTATUS\\tCHART\\n'; printf 'ingress\\tcheckout\\t3\\tnow\\tdeployed\\tingress-1.0\\n'; fi ;;
  status) echo "STATUS: deployed" ;;
esac
""",
            )
            _write_exec(
                mock_bin / "podman",
                f"""#!/bin/sh
printf 'podman:%s\\n' "$*" >> '{cmd_log}'
case "$1" in
  ps) printf 'abc123\\tweb\\tdocker.io/library/nginx:latest\\tUp 1h\\n' ;;
  images) printf 'img999\\tlocalhost/app:dev\\t42MB\\n' ;;
  volume) printf 'pgdata\\tlocal\\n' ;;
  network) printf 'appnet\\tbridge\\n' ;;
  info) echo "true" ;;
  system) echo "local*" ;;
  logs) echo "listening on :8080" ;;
  inspect|image) echo '{{"Id":"abc123"}}' ;;
esac
""",
            )
            _write_exec(mock_bin / "ss", f"#!/bin/sh\nprintf 'ss:%s\\n' \"$*\" >> '{cmd_log}'\nprintf 'tcp LISTEN 0 128 127.0.0.1:8080 0.0.0.0:*\\n'\n")
            _write_exec(mock_bin / "ip", f"#!/bin/sh\nprintf 'ip:%s\\n' \"$*\" >> '{cmd_log}'\nprintf 'lo UNKNOWN 127.0.0.1/8\\n'\n")

            ro_env = env.copy()
            ro_env["PATH"] = str(mock_bin)

            # k8s.toml sources + pod preview
            k8s_doc = tomllib.loads((REPO_ROOT / "television" / "cable" / "k8s.toml").read_text(encoding="utf-8"))
            pod_rows = subprocess.run(
                ["sh", "-c", _source_commands(k8s_doc)[0]],
                env=ro_env,
                capture_output=True,
                text=True,
                check=True,
            ).stdout.splitlines()
            self.assertTrue(any("staging-cluster" in r and "checkout" in r and "api-0" in r for r in pod_rows), pod_rows)
            r_k8s_prev = _run_preview(k8s_doc["preview"]["command"], ["pod", "staging-cluster", "checkout", "api-0"], ro_env)
            self.assertEqual(r_k8s_prev.returncode, 0)
            self.assertIn("Active Context:   staging-cluster", r_k8s_prev.stdout)
            self.assertIn("Active Namespace: checkout", r_k8s_prev.stdout)
            self.assertIn("READ-ONLY", r_k8s_prev.stdout)

            # Also verify oc fallback when kubectl is absent
            oc_bin = _make_min_bin(base, ("sh", "printf", "awk", "sed", "head", "tail", "tr"))
            _write_exec(
                oc_bin / "oc",
                """#!/bin/sh
case "$1 $2" in
  'config current-context') echo "ocp-prod" ;;
  'config view') echo "openshift-gitops" ;;
  'get pods') printf 'openshift-gitops\\targocd-0\\t1/1\\tRunning\\t0\\t5d\\n' ;;
esac
""",
            )
            oc_env = env.copy()
            oc_env["PATH"] = str(oc_bin)
            oc_rows = subprocess.run(
                ["sh", "-c", _source_commands(k8s_doc)[0]],
                env=oc_env,
                capture_output=True,
                text=True,
                check=True,
            ).stdout.splitlines()
            self.assertTrue(any("ocp-prod" in r and "argocd-0" in r for r in oc_rows), oc_rows)

            # containers.toml sources + preview
            ct_doc = tomllib.loads((REPO_ROOT / "television" / "cable" / "containers.toml").read_text(encoding="utf-8"))
            ct_rows = subprocess.run(
                ["sh", "-c", _source_commands(ct_doc)[0]],
                env=ro_env,
                capture_output=True,
                text=True,
                check=True,
            ).stdout.splitlines()
            self.assertTrue(any("podman\tabc123" in r for r in ct_rows), ct_rows)
            r_ct_prev = _run_preview(ct_doc["preview"]["command"], ["container", "podman", "abc123"], ro_env)
            self.assertEqual(r_ct_prev.returncode, 0)
            self.assertIn("Runtime: podman (rootless=true)", r_ct_prev.stdout)
            self.assertIn("inspect (read-only)", r_ct_prev.stdout)

            # api-db.toml discovers fixtures & enforces read-only advice without executing DB writes
            proj = base / "proj"
            proj.mkdir()
            (proj / "openapi.yaml").write_text("openapi: 3.1.0\ninfo:\n  title: Demo\n", encoding="utf-8")
            (proj / "app.sqlite").write_bytes(b"SQLite format 3\x00")
            api_doc = tomllib.loads((REPO_ROOT / "television" / "cable" / "api-db.toml").read_text(encoding="utf-8"))
            api_rows = subprocess.run(
                ["sh", "-c", _source_commands(api_doc)[1]],
                cwd=proj,
                env=ro_env,
                capture_output=True,
                text=True,
                check=True,
            ).stdout.splitlines()
            self.assertTrue(any("openapi.yaml" in r for r in api_rows), api_rows)
            self.assertTrue(any("app.sqlite" in r and "harlequin --read-only" in r for r in api_rows), api_rows)
            r_db_prev = _run_preview(api_doc["preview"]["command"], ["db", "app.sqlite", "Database", "ro"], ro_env, cwd=proj)
            self.assertIn("harlequin --read-only app.sqlite", r_db_prev.stdout)

            # net-diag.toml sources
            net_doc = tomllib.loads((REPO_ROOT / "television" / "cable" / "net-diag.toml").read_text(encoding="utf-8"))
            for cmd in _source_commands(net_doc):
                r_net = subprocess.run(["sh", "-c", cmd], env=ro_env, capture_output=True, text=True, check=True)
                self.assertTrue(r_net.stdout.strip())

            # Assert zero mutating subcommands were ever invoked
            invoked = cmd_log.read_text(encoding="utf-8")
            for forbidden in ("apply", "delete", "patch", "edit", "exec", "rm ", "kill", "stop", "restart", "upgrade"):
                self.assertNotIn(forbidden, invoked, msg=f"Mutating command '{forbidden}' found in:\n{invoked}")


class TestSshSafetyAndIsolation(unittest.TestCase):
    def test_05_ssh_hosts_parsing_rejects_injection_and_wildcards(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-ssh-") as td:
            base = Path(td)
            env = _isolated_env(base)
            ssh_dir = Path(env["HOME"]) / ".ssh"
            ssh_dir.mkdir(mode=0o700)
            (ssh_dir / "config").write_text(
                """# sample ssh config
Host prod-web
  HostName 10.10.1.10

Host staging_01 bastion.internal # trailing comment
  User deploy

Host=db-primary db-replica
  Port 2222

  host   edge-gw
Host ops@10.0.0.5

# Dangerous / non-concrete entries that MUST be rejected:
Host *
Host *.prod.example.com
Host !bastion-exclude
Host ?web
Host -oProxyCommand=id
Host +evil-option
Host bad;rm -rf /
Host $(touch PWNED)
Host `id`
Host quote'host
""",
                encoding="utf-8",
            )

            doc = tomllib.loads((REPO_ROOT / "television" / "cable" / "ssh-hosts.toml").read_text(encoding="utf-8"))
            r = subprocess.run(
                ["sh", "-c", _source_commands(doc)[0]],
                env=env,
                capture_output=True,
                text=True,
                check=True,
            )
            hosts = [ln.strip() for ln in r.stdout.splitlines() if ln.strip()]
            self.assertEqual(
                hosts,
                sorted([
                    "prod-web",
                    "staging_01",
                    "bastion.internal",
                    "db-primary",
                    "db-replica",
                    "edge-gw",
                    "ops@10.0.0.5",
                ]),
            )

            # Preview refuses unsafe host targets without invoking ssh
            mock_bin = _make_min_bin(base, ("sh", "bash", "printf", "grep"))
            ssh_log = base / "ssh.log"
            _write_exec(mock_bin / "ssh", f"#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{ssh_log}'\n")
            s_env = env.copy()
            s_env["PATH"] = str(mock_bin)

            for bad in ("-oProxyCommand=id", "+evil", "*.prod", "foo bar", ""):
                r_prev = _run_preview(doc["preview"]["command"], [bad], s_env)
                self.assertEqual(r_prev.returncode, 0)
                self.assertIn("Refused unsafe SSH target", r_prev.stdout)
            self.assertFalse(ssh_log.exists(), "ssh was invoked on unsafe preview target")

            # Preview on valid host displays plain remote policy and calls ssh -G -- <host>
            r_good = _run_preview(doc["preview"]["command"], ["prod-web"], s_env)
            self.assertEqual(r_good.returncode, 0)
            self.assertIn("Plain remote SSH", r_good.stdout)
            self.assertIn("-G -- prod-web", ssh_log.read_text(encoding="utf-8"))

            # tmux/ssh-window rejects -, +, whitespace, globs, metachars and passes `--` cleanly
            ssh_log.unlink()
            for bad in ("-oProxyCommand=id", "+evil", "*.prod", "!neg", "a b", "bad;cmd", "$(id)"):
                r_win = subprocess.run(
                    [str(SSH_WINDOW), bad],
                    env=s_env,
                    capture_output=True,
                    text=True,
                )
                self.assertNotEqual(r_win.returncode, 0, msg=f"ssh-window accepted unsafe target: {bad!r}")
            self.assertFalse(ssh_log.exists())

            r_ok = subprocess.run(
                [str(SSH_WINDOW), "prod-web"],
                env=s_env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(r_ok.returncode, 0, msg=r_ok.stderr)
            self.assertEqual(ssh_log.read_text(encoding="utf-8").strip(), "-- prod-web")


class TestAiLaunchAndCapture(unittest.TestCase):
    def test_06_ai_launch_missing_tools_and_tmux_project_scope_non_mutation(self) -> None:
        with tempfile.TemporaryDirectory(prefix="ak-ai-", ignore_cleanup_errors=True) as td:
            base = Path(td)
            env = _isolated_env(base)
            sock = f"ak-ai-{os.getpid()}"
            self.addCleanup(_kill_tmux, base / "tmx", sock, env)

            # Seed mock AI provider configs to verify zero reads/writes/mutations
            cfg_home = Path(env["XDG_CONFIG_HOME"])
            home = Path(env["HOME"])
            oc_cfg = cfg_home / "opencode" / "opencode.json"
            codex_cfg = home / ".codex" / "config.toml"
            gem_cfg = home / ".gemini" / "settings.json"
            oc_cfg.parent.mkdir(parents=True)
            codex_cfg.parent.mkdir(parents=True)
            gem_cfg.parent.mkdir(parents=True)
            oc_cfg.write_text('{"model": "sentinel-model", "apiKey": "do-not-touch"}\n', encoding="utf-8")
            codex_cfg.write_text('model = "sentinel-codex"\n', encoding="utf-8")
            gem_cfg.write_text('{"security": {"auth": "sentinel"}}\n', encoding="utf-8")
            sentinels = {p: _sha256(p) for p in (oc_cfg, codex_cfg, gem_cfg)}

            # 1. Missing AI CLIs degrade gracefully
            no_ai_bin = _make_min_bin(base, ("bash", "sh", "tmux", "python3", "realpath", "dirname", "date", "mkdir", "chmod", "mktemp", "mv", "rm", "tr", "awk", "sha256sum"))
            miss_env = env.copy()
            miss_env["PATH"] = str(no_ai_bin)
            r_list_miss = subprocess.run([str(AI_LAUNCH), "--list"], env=miss_env, capture_output=True, text=True, check=True)
            for t in ("opencode", "agy", "codex"):
                self.assertIn(f"{t}\tmissing\t", r_list_miss.stdout)
                r_m = subprocess.run([str(AI_LAUNCH), t, "--dry-run"], env=miss_env, capture_output=True, text=True)
                self.assertEqual(r_m.returncode, 0, msg=r_m.stderr)
                self.assertIn("not installed", r_m.stderr)

            # 2. Populated mock AI CLIs + isolated tmux server with projA & projB
            ai_bin = _make_min_bin(base, ("bash", "sh", "tmux", "python3", "realpath", "dirname", "date", "mkdir", "chmod", "mktemp", "mv", "rm", "tr", "awk", "sha256sum", "sleep", "cat"))
            ai_log = base / "ai-invocations.log"
            for t in ("opencode", "agy", "codex"):
                _write_exec(
                    ai_bin / t,
                    f"#!/bin/sh\nprintf '%s|cwd=%s|args=%s\\n' '{t}' \"$PWD\" \"$*\" >> '{ai_log}'\nsleep 5\n",
                )
            ai_env = env.copy()
            ai_env["PATH"] = str(ai_bin)

            r_list_ok = subprocess.run([str(AI_LAUNCH), "--list"], env=ai_env, capture_output=True, text=True, check=True)
            for t in ("opencode", "agy", "codex"):
                self.assertIn(f"{t}\tinstalled\t", r_list_ok.stdout)

            proj_a = base / "projA"
            proj_b = base / "projB"
            proj_a.mkdir()
            proj_b.mkdir()

            subprocess.run(
                ["tmux", "-L", sock, "-f", str(TMUX_CONF), "new-session", "-d", "-s", "projA", "-c", str(proj_a), "printf '\\033[31mERR_CANARY\\033[0m\\033]0;win\\007\\n'; sleep 30"],
                env=ai_env,
                check=True,
                capture_output=True,
            )
            subprocess.run(
                ["tmux", "-L", sock, "new-session", "-d", "-s", "projB", "-c", str(proj_b), "sleep 30"],
                env=ai_env,
                check=True,
                capture_output=True,
            )

            info_a = subprocess.run(
                ["tmux", "-L", sock, "display-message", "-p", "-t", "=projA:", "#{socket_path}|#{pid}|#{pane_id}"],
                env=ai_env,
                capture_output=True,
                text=True,
                check=True,
            ).stdout.strip()
            sock_path, server_pid, pane_a = info_a.split("|")
            client_env = ai_env.copy()
            client_env["TMUX"] = f"{sock_path},{server_pid},0"
            client_env["TMUX_PANE"] = pane_a

            # Launch opencode, agy, codex scoped to projA
            for tool, extra in (("opencode", []), ("agy", ["--", "--check"]), ("codex", [])):
                r_launch = subprocess.run(
                    [str(AI_LAUNCH), tool, "--pane", pane_a, *extra],
                    env=client_env,
                    capture_output=True,
                    text=True,
                )
                self.assertEqual(r_launch.returncode, 0, msg=f"{tool} launch failed: {r_launch.stderr}")

            wins_a = subprocess.run(
                ["tmux", "-L", sock, "list-windows", "-t", "=projA", "-F", "#{window_name}|#{pane_current_path}"],
                env=ai_env,
                capture_output=True,
                text=True,
                check=True,
            ).stdout.splitlines()
            wins_b = subprocess.run(
                ["tmux", "-L", sock, "list-windows", "-t", "=projB", "-F", "#{window_name}"],
                env=ai_env,
                capture_output=True,
                text=True,
                check=True,
            ).stdout.splitlines()

            for expected_win in ("ai-opencode", "ai-agy", "ai-codex"):
                self.assertTrue(any(w.startswith(f"{expected_win}|") for w in wins_a), msg=f"Missing {expected_win} in projA: {wins_a}")
                self.assertNotIn(expected_win, wins_b, msg=f"{expected_win} leaked into projB")

            # Wait briefly for pane commands to log invocations
            deadline = time.monotonic() + 5.0
            while time.monotonic() < deadline:
                if ai_log.exists() and len(ai_log.read_text(encoding="utf-8").splitlines()) >= 3:
                    break
                time.sleep(0.1)
            log_lines = ai_log.read_text(encoding="utf-8")
            self.assertIn(f"opencode|cwd={proj_a.resolve()}|args={proj_a.resolve()}", log_lines)
            self.assertIn(f"agy|cwd={proj_a.resolve()}|args=--check", log_lines)
            self.assertIn(f"codex|cwd={proj_a.resolve()}|args=", log_lines)

            # 3. Output capture writes sanitized file strictly under XDG_RUNTIME_DIR
            time.sleep(0.2)
            r_cap = subprocess.run(
                [str(AI_LAUNCH), "--capture", "--pane", pane_a, "--lines", "50"],
                env=client_env,
                capture_output=True,
                text=True,
                check=True,
            )
            cap_path = Path(r_cap.stdout.strip())
            self.assertTrue(cap_path.is_file(), f"Capture file missing: {cap_path}")
            self.assertTrue(
                str(cap_path).startswith(env["XDG_RUNTIME_DIR"]),
                msg=f"Capture escaped XDG_RUNTIME_DIR: {cap_path}",
            )
            self.assertNotIn("/tmp/" + "opencode", str(cap_path))
            self.assertEqual(stat.S_IMODE(cap_path.stat().st_mode), 0o600)
            cap_text = cap_path.read_text(encoding="utf-8")
            self.assertIn("ERR_CANARY", cap_text)
            self.assertNotIn("\x1b", cap_text)
            self.assertNotIn("\x07", cap_text)

            # --capture --out refuses symlink and directory destinations
            sym_out = base / "sym-cap.txt"
            sym_out.symlink_to(base / "target.txt")
            r_sym = subprocess.run(
                [str(AI_LAUNCH), "--capture", "--pane", pane_a, "--out", str(sym_out)],
                env=client_env,
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(r_sym.returncode, 0)
            dir_out = base / "dir-cap"
            dir_out.mkdir()
            r_dir = subprocess.run(
                [str(AI_LAUNCH), "--capture", "--pane", pane_a, "--out", str(dir_out)],
                env=client_env,
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(r_dir.returncode, 0)

            # Verify AI CLI configs were completely untouched
            for cfg_path, old_hash in sentinels.items():
                self.assertEqual(_sha256(cfg_path), old_hash, f"AI CLI config mutated: {cfg_path}")


class TestFishDevopsHelpers(unittest.TestCase):
    def test_07_fish_syntax_non_conflicting_abbrs_and_wrappers(self) -> None:
        r_syn = subprocess.run(["fish", "-n", str(FISH_DEVOPS)], capture_output=True, text=True)
        self.assertEqual(r_syn.returncode, 0, msg=r_syn.stderr)

        # Ensure zero duplicate abbreviation names vs fish/config.fish section 15
        cfg_abbrs = set(re.findall(r"'([a-zA-Z0-9_-]+)\s+[^']+'\s*\\?", FISH_CONFIG.read_text(encoding="utf-8")))
        devops_abbrs = {"tvpd", "tvk", "tvsys", "tvj", "tvssh", "tvapi", "tvnet"}
        self.assertEqual(cfg_abbrs & devops_abbrs, set())

        with tempfile.TemporaryDirectory(prefix="ak-fish-devops-") as td:
            base = Path(td)
            env = _isolated_env(base)
            fish_cfg = Path(env["XDG_CONFIG_HOME"]) / "fish"
            fish_cfg.mkdir(parents=True, exist_ok=True)
            for sub in ("config.fish", "conf.d", "functions", "completions"):
                src = REPO_ROOT / "fish" / sub
                dst = fish_cfg / sub
                if src.exists() and not dst.exists():
                    dst.symlink_to(src)

            # Restricted PATH: fish + awk + coreutils, missing kubectl/oc/podman/k9s/harlequin/opencode
            min_bin = _make_min_bin(base, ("fish", "awk", "sh", "bash", "env", "printf", "tr", "dirname", "realpath", "uname", "id", "cat"))
            if shutil.which("tv"):
                (min_bin / "tv").symlink_to(shutil.which("tv"))
            min_env = env.copy()
            min_env["PATH"] = str(min_bin)

            r_ctx = subprocess.run(
                [
                    "fish",
                    "-i",
                    "-c",
                    f"set -gx PATH '{min_bin}'; infra-context; k9s-ro; podman-ro; harlequin-ro; ai-open --list; ai-open opencode; abbr --show",
                ],
                env=min_env,
                capture_output=True,
                text=True,
                timeout=10,
            )
            self.assertEqual(r_ctx.returncode, 0, msg=f"stderr={r_ctx.stderr}\nstdout={r_ctx.stdout}")
            self.assertIn("Active Infrastructure Context (read-only)", r_ctx.stdout)
            self.assertIn("unavailable", r_ctx.stdout)
            if shutil.which("tv"):
                for a in devops_abbrs:
                    self.assertIn(f"abbr -a -- {a} ", r_ctx.stdout)

            # Verify k9s-ro, harlequin-ro, and ssh-plain security with mock binaries
            mock_bin = _make_min_bin(base, ("fish", "awk", "sh", "bash", "env", "printf", "tr", "dirname", "realpath", "uname", "id", "cat"))
            call_log = base / "fish-calls.log"
            _write_exec(mock_bin / "kubectl", "#!/bin/sh\ncase \"$1 $2\" in 'config current-context') echo ctx-a ;; 'config view') echo ns-a ;; esac\n")
            _write_exec(mock_bin / "k9s", f"#!/bin/sh\nprintf 'k9s:%s\\n' \"$*\" >> '{call_log}'\n")
            _write_exec(mock_bin / "harlequin", f"#!/bin/sh\nprintf 'harlequin:%s\\n' \"$*\" >> '{call_log}'\n")
            _write_exec(mock_bin / "ssh", f"#!/bin/sh\nprintf 'ssh:%s\\n' \"$*\" >> '{call_log}'\n")
            f_env = env.copy()
            f_env["PATH"] = str(mock_bin)

            r_ro = subprocess.run(
                ["fish", "-i", "-c", f"set -gx PATH '{mock_bin}'; k9s-ro; harlequin-ro; ssh-plain prod-host"],
                env=f_env,
                capture_output=True,
                text=True,
                timeout=10,
            )
            self.assertEqual(r_ro.returncode, 0, msg=r_ro.stderr)
            self.assertIn("Kubernetes Context: ctx-a | Namespace: ns-a | Mode: --readonly", r_ro.stdout)
            calls = call_log.read_text(encoding="utf-8")
            self.assertIn("k9s:--readonly", calls)
            self.assertIn("harlequin:--read-only", calls)
            self.assertIn("ssh:-- prod-host", calls)

            # ssh-plain refuses unsafe destinations
            for bad in ("-oProxyCommand=id", "+evil"):
                r_bad = subprocess.run(
                    ["fish", "-i", "-c", f"set -gx PATH '{mock_bin}'; ssh-plain '{bad}'"],
                    env=f_env,
                    capture_output=True,
                    text=True,
                    timeout=10,
                )
                self.assertNotEqual(r_bad.returncode, 0, msg=f"ssh-plain accepted unsafe target {bad!r}")


if __name__ == "__main__":
    unittest.main()

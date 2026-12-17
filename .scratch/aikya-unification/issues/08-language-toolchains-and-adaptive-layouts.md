# 08: Language toolchains, adaptive workspace layouts, and untrusted-hook safety

**What to build:** Unify project-aware development workflows for Rust (`cargo`), Go, Python (`uv`), C/C++ (`cmake`/`clangd`), and Zig (where installed) across Tmux, Fish, Television, and Neovim. Opening workspace layouts adapts to detected repository manifests, task discovery surfaces Cargo/UV/Go/CMake/Just targets safely without requiring a `Justfile`, toolchain managers (`mise`, `direnv`, `uv`, `rustup`) coordinate without version conflicts, and untrusted repository hooks or environment scripts are never executed automatically.

**Blocked by:** 02: Shared integration contracts, ADRs, and keybinding conflict validator; 03: Canonical repo unification, exclusion cleanup, and backup-safe sync CLI; 04: Kitty and Tmux runtime, multi-worktree isolation, and RHEL SSH portability

**Status:** resolved

- [x] Workspace layout selection detects project manifests (Rust, Go, Python, C/C++, Zig, infra) to construct adaptive Tmux windows while keeping explicit language choices functional
- [x] Task discovery surfaces build, run, test, lint, format, debug, benchmark, and doc commands across Fish, Television, and Neovim without forcing a custom build runner or modifying toolchain ownership
- [x] Environment and version coordination across `mise`, `direnv`, `uv`, and `rustup` avoids PATH conflicts and blocks automatic execution of untrusted repository hooks, `.venv` scripts, or task files
- [x] Isolated multi-language and security tests verify manifest detection, build/test/debug wiring, and refusal to run untrusted hooks automatically

## Comments

- **Deliverables:**
  - `tmux/scripts/workspace` & `tmux/layouts/zig.conf`: Added manifest auto-detection (`Cargo.toml` → `rust`, `go.mod`/`go.work` → `go`, `pyproject.toml`/`uv.lock`/`requirements.txt`/`setup.py`/`setup.cfg`/`Pipfile` → `python`, `CMakeLists.txt`/`meson.build`/`compile_commands.json` → `cpp`, `build.zig`/`build.zig.zon` → `zig`, `*.tf`/`terraform.tfstate`/`Chart.yaml`/`kustomization.{yaml,yml}`/`ansible.cfg` → `infra`, fallback → `general`) with `--auto`/`--detect` support, preserved explicit layout selection and idempotency, guarded optional binaries, and never auto-executed build/test/deploy/`.envrc`/`.venv`/`Justfile`/`Makefile`/`.nvim-tasks.json`.
  - `television/cable/tasks.toml`: Static POSIX `sh`/`awk` task discovery across Cargo, UV/Python, Go, CMake, Zig, and optional `Justfile` (`build`, `run`, `test`, `lint`, `format`, `debug`, `benchmark`, `doc`) without requiring a `Justfile` or executing untrusted task files.
  - `fish/conf.d/aikya-toolchains.fish`: Deterministic, deduplicated PATH coordination across `mise`, `direnv`, `uv`, `rustup`, `go`, `cmake`, and `zig` with zero startup subprocesses (no `go env GOBIN`), relying on `direnv allow`, never auto-sourcing `.venv/bin/activate.fish` on `cd`, and providing safe Zig abbreviations, `tasks` (`commandline -r`), and read-only `toolchain-info`.
  - `nvim/lua/core/{toolchain,project,build,run}.lua` & `nvim/lua/plugins/formatting.lua`: Added `toolchain.resolve_bin()` to unwrap `mise/shims` directly to installed binaries (eliminating the isolated-`XDG_DATA_HOME` `terraform_fmt` re-download/timeout bug in `conform.nvim`) and bumped `format_on_save` `timeout_ms` to `1500`; extended manifest/build coordination for Cargo, Go, Python (`uv`/`pytest`/`ruff`), CMake, and Zig; enforced symlink refusal (`fs_lstat`) and non-auto-execution of `.nvim-tasks.json` while preserving headless non-interactive `:Task <name>`.
  - `sync.d/08-toolchains.json`: Added manifest fragment for `tmux/layouts/zig.conf`, `television/cable/tasks.toml`, and `fish/conf.d/aikya-toolchains.fish`.
- **Verification:**
  - `python3 -m unittest tests/test_toolchains_security.py` → 6/6 passed.
  - All 5 Neovim native suites (`nvim/scripts/check.sh`, `check-languages.sh`, `check-debug.sh`, `check-overhaul.sh`, `check-projects.sh`) passed.
  - `bash -n tmux/scripts/workspace`, `fish -n fish/conf.d/aikya-toolchains.fish`, `scripts/keybinds-check --check`, `tmux/tests/workflow-test.sh`, and `bin/sync --dry-run` passed.

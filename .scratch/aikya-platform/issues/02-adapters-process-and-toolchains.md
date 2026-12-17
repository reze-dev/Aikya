# 02: Implement `aikya-adapters` Process Runner, Capabilities, and Toolchain Detection

**Lane:** Lane 2 (`aikya-adapters` Process, Capabilities, and Toolchains)
**Blocked by:** None (Stage A locked contracts and crate traits)
**Status:** ready-for-agent
**Covers:** `D-04`, `D-08`, `REQ-04`, `REQ-05`, `REQ-11`

## Owned Files

Modify only these paths:

- `crates/aikya-adapters/src/process.rs`
- `crates/aikya-adapters/src/capability.rs`
- `crates/aikya-adapters/src/toolchain.rs`
- `crates/aikya-adapters/tests/toolchain_tests.rs` (new file)
- `television/cable/tasks.toml`
- `fish/conf.d/aikya-toolchains.fish`
- `nvim/lua/core/project.lua`
- `nvim/lua/core/toolchain.lua`
- `nvim/lua/core/build.lua`
- `nvim/lua/core/run.lua`
- `tests/test_toolchains_security.py`

Do not modify `crates/aikya-adapters/src/lib.rs`, `crates/aikya-adapters/src/error.rs`, `git.rs`, `tmux.rs`, `neovim.rs`, `picker.rs`, root `Cargo.toml`, or `crates/aikya-cli/**`.

## Scope and Requirements

1. Harden `StdProcessRunner` to pass `OsString` argv directly to `std::process::Command` with zero `sh -c` string construction.
2. Enforce explicit working directories, bounded timeouts, capped output buffers, and child process-group termination on timeout or `SIGINT`.
3. Preserve arbitrary Unix bytes, spaces, quotes, leading `-`, Unicode, and trailing newlines across `ProcessSpec` boundaries.
4. Implement `CapabilityDetector` with bounded probes covering core tools, toolchains, `kubectl`, `oc`, `podman`, `terraform`, `glow`, `delta`, and `spf`.
5. Implement unified passive project marker detection and safe `ToolchainAdapter` action discovery across all five languages (`D-08`).
6. Support `RustAdapter` (`cargo`), `ZigAdapter` (`zig`), `GoAdapter` (`go`), `CppAdapter` (`xmake` provisional, CMake, Meson), and `PythonAdapter` (`uv`).
7. Fix `D-08` in `television/cable/tasks.toml` by removing the broken CMake `Run` build duplicate and directory GDB string.
8. Align `fish/conf.d/aikya-toolchains.fish` and `nvim/lua/core/{project,toolchain,build,run}.lua` onto one shared root and marker policy (`D-08`).
9. Enforce the `Untrusted Repository` invariant so discovery never executes `.envrc`, `.venv`, `Justfile`, `Makefile`, or `.nvim-tasks.json` (`REQ-05`).

## Acceptance Criteria

- [ ] Run unit tests verifying `StdProcessRunner` preserves spaces, quotes, Unicode, leading `-`, and trailing newlines in argv.
- [ ] Run timeout and output-cap tests confirming `StdProcessRunner` kills timed-out children and returns `AdapterError::Timeout`.
- [ ] Run capability probe tests with mocked and missing binaries confirming `oc` absence degrades cleanly without error.
- [ ] Verify `CppAdapter` provisional markers emit only valid, complete runnable commands on CMake and Meson fixtures (`D-08`).
- [ ] Run mixed-language fixtures confirming `aikya-adapters`, `tasks.toml`, Fish, and Neovim agree on resolved project roots (`D-08`).
- [ ] Run passive discovery over sentinel `.envrc`, `.venv`, `Justfile`, `Makefile`, and `.nvim-tasks.json` files confirming zero execution (`REQ-05`).
- [ ] Run `cargo test -p aikya-adapters --test toolchain_tests` and `python3 -m unittest tests/test_toolchains_security.py` with full passes.
- [ ] Run `cargo clippy -p aikya-adapters --all-targets -- -D warnings` and `fish -n fish/conf.d/aikya-toolchains.fish` cleanly.
- [ ] Verify all new docstrings and error messages follow [writing-policy.md](../../../docs/standards/writing-policy.md).

## Comments

- Ready for Stage B Lane 2 execution.

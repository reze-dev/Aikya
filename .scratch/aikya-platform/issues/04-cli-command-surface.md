# 04: Implement Full `aikya-cli` Command Surface and Output Contracts

**Lane:** Lane 4 (`aikya-cli` Command Surface)
**Blocked by:** None (Stage A locked contracts and crate traits)
**Status:** ready-for-agent
**Covers:** `D-02`, `D-07`, `D-08`, `REQ-01`, `REQ-03`, `REQ-04`, `REQ-05`, `REQ-11`, `REQ-12`

## Owned Files

Modify only these paths:

- `crates/aikya-cli/**`

Do not modify `crates/aikya-domain/**`, `crates/aikya-store/**`, `crates/aikya-adapters/**`, root `Cargo.toml`, `templates/**`, shell scripts, or Nix files.

## Scope and Requirements

1. Implement all 25 subcommands in [rust-cli.md](../../../docs/architecture/rust-cli.md): `init`, `project`, `lifecycle`, `template`, `requirement`, `issue`, `task`, `milestone`, `deliverable`, and `approval`.
2. Also implement `work`, `run`, `workspace`, `editor`, `dashboard`, `export`, `import`, `doc`, `backup`, `doctor`, `config`, `theme`, `keybindings`, `completion`, and `version`.
3. Support global flags before subcommands: `--json`, `--tsv`, `--quiet`, `--config`, `--project`, `--no-interactive`, and `--yes`.
4. Reject combining `--json` and `--tsv` with exit code `2`. Reject interactive prompts when `--no-interactive` or `--json` is active.
5. Emit `--json` envelopes `{"schema_version": 1, "ok": true, "result": ...}` on stdout and keep diagnostics on stderr (`REQ-04`).
6. Serialize non-UTF-8 Unix paths in JSON as `{"display": "...", "bytes_hex": "..."}` without dropping raw bytes.
7. Map domain, store, adapter, cancel, and timeout failures to exit codes `0`..`6` and `130` (`REQ-04`).
8. Wire `aikya workspace` and `aikya editor open --line N --column N`. Enforce `--create` separation and exit `3` when absent (`D-02`, `REQ-03`).
9. Wire `aikya run` and `aikya task discover` through passive `ToolchainAdapter` lookup. Record `WorkflowExecution` rows with explicit cwd and argv (`D-08`, `REQ-05`).
10. Wire `aikya theme get` and `aikya theme set <dark|light>` onto unified `Runtime Theme State` (`D-07`).
11. Implement `aikya doctor` probing binary origins, versions, socket permissions, `registry.db`, and SQLite integrity without mutating files.
12. Write CLI help and diagnostics per ASD-STE100 Issue 9 (`REQ-11`). Keep CLI peak RSS under 32 MiB on 10,000 records (`REQ-12`).

## Acceptance Criteria

- [ ] Run `assert_cmd` integration tests covering every subcommand in human, `--json`, `--tsv`, and `--quiet` modes (`REQ-04`).
- [ ] Verify invalid flags, malformed `.aikya.toml`, missing tools, policy refusals, and `SIGINT` return exit codes `2`..`6` and `130`.
- [ ] Verify `aikya --json` writes single-object JSON envelopes on stdout with zero stray status text.
- [ ] Verify non-UTF-8 path fixtures emit lossless `bytes_hex` JSON payloads and pass verbatim `OsString` arguments.
- [ ] Verify `aikya completion fish`, `bash`, and `zsh` emit valid non-empty completions from the `clap` graph.
- [ ] Measure peak RSS on a 10,000-work-item SQLite fixture confirming memory stays below 32 MiB (`REQ-12`).
- [ ] Run `cargo test -p aikya-cli` and `cargo clippy -p aikya-cli --all-targets -- -D warnings` with zero warnings.
- [ ] Verify all `clap` help strings and error texts contain zero contractions, zero prose semicolons, and short active sentences (`REQ-11`).

## Comments

- Ready for Stage B Lane 4 execution.

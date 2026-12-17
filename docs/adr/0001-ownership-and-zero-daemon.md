# ADR 0001: Single-Source Ownership Boundaries and Zero-Daemon Architecture

Status: Amended (2026-12-18)

## Context and Decision

AIKYA enforces strict single-source ownership per **Managed Layer** and maintains an absolute zero-daemon rule.

The environment runs zero background daemons, zero resident services, zero message brokers, and zero custom IPC servers. The `aikya` CLI executes as one synchronous Rust process per command with zero Tokio or async runtimes.

Cross-tool integration uses native CLI flags, environment variables, Unix sockets, Neovim RPC (`nvim --headless -l`), Tmux hooks, and `SIGUSR1` signals.

## Amendment: Daemon-Free Embedded SQLite

This amendment permits daemon-free, embedded per-project SQLite storage for mutable project lifecycle and work-item state.

The `aikya-store` crate opens the `.aikya.db` file of each project in-process through `rusqlite`. Connections enable `PRAGMA journal_mode = WAL` and `PRAGMA foreign_keys = ON`.

Embedded SQLite introduces no background daemon, no resident socket server, and no custom IPC broker. Each read or write **Transaction** runs synchronously inside the invoking CLI process and closes on exit.

## Considered Options

- **Custom coordinator daemon:** AIKYA rejects a resident daemon because it adds a failure domain, startup latency, and SSH drift.
- **Unstructured Markdown state files:** AIKYA rejects scattered mutable files because they lack relational integrity, atomic audits, and full-text search.
- **Zero-daemon integration with embedded SQLite (chosen):** Native tools keep ownership while `aikya` stores project state synchronously via `rusqlite`.

## Consequences

- Tmux owns workspace multiplexing, and Neovim owns editor buffers through per-session **Managed Editor** sockets under **Runtime Root**.
- Kitty reloads color themes through `SIGUSR1` (`allow_remote_control no`), and Fish shell hooks stay reactive.
- Integration helpers stay stateless outside **Runtime Root**, `$XDG_CACHE_HOME/aikya/theme/`, `$XDG_STATE_HOME/aikya/`, and `.aikya.db`.
- Every integration helper fails closed to safe local defaults when an optional binary or socket does not exist.
- AIKYA removes **Excluded Tool** references from managed scope without deleting existing user files on disk. Excluded tools include `lazygit`, `rex`, `rune`, `tuios`, `zellij`, `screen`, `stow`, and `nushell`.

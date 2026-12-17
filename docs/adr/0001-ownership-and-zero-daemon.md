# ADR 0001: Single-Source Ownership Boundaries and Zero-Daemon Architecture

AIKYA is organized as a pure systems-integration repository with strict single-source ownership per **Managed Layer** and zero custom background daemons, databases, or message brokers. All cross-tool integration uses native CLI flags, environment variables, Unix domain sockets, Neovim MessagePack RPC (`nvim --headless -l`), Tmux hooks/formats, and signals (`SIGUSR1`).

## Considered Options

- **Custom coordinator daemon (Unix socket / SQLite state):** rejected because it introduces an extra failure domain, startup latency, lifecycle drift across SSH/headless environments, and operational state that duplicates Tmux and Neovim's native IPC.
- **Native-first zero-daemon integration (chosen):** each tool remains independently runnable and debuggable; Tmux owns multiplexing/session state, Neovim owns editor buffers via per-session `--listen` sockets, Kitty reloads palettes via `SIGUSR1` (`allow_remote_control no`), and shell hooks stay strictly reactive.

## Consequences

- Every integration helper (`editor`, `spf-route`, `theme-switch`, `sessionizer`) is stateless across invocations except for verified `$XDG_RUNTIME_DIR/ak/` metadata and `$XDG_CACHE_HOME/aikya/theme/` outputs, failing closed to safe local defaults when a helper or optional binary is absent.
- Excluded tools (`lazygit`, `rex`, `rune`, `tuios`, `nushell`) are removed from AIKYA's managed scope without deleting pre-existing user files on disk.

# ADR 0003: Discovery Division Across `tv`, `fzf`, and `zoxide`

AIKYA assigns explicit, non-overlapping responsibilities to **Television (`tv`)**, **Fzf**, and **Zoxide** instead of letting two interactive pickers compete for the same shortcuts or mutate runtime state.

## Considered Options

- **Fzf for everything / custom shell scripts:** loses `tv`'s structured multi-source `cable/*.toml` channels, rich previews, and action pickers for Git, tasks, Kubernetes, and notes.
- **`tv` replacing Fzf everywhere:** adds unnecessary coupling inside headless Tmux popups and simple line-oriented selection plumbing (`sessionizer`, `palette`, `spf-editor` directory prompt) where `fzf` is minimal and universally available.
- **Explicit three-way division (chosen):** `tv` owns rich contextual discovery (`Ctrl-R` shell history and `Ctrl-T` smart autocomplete in Fish with `FZF_CTRL_R_COMMAND=''`/`FZF_CTRL_T_COMMAND=''`, plus Tmux `Prefix T` and domain `cable/*.toml` channels); `fzf` owns `Alt-C` directory jump in Fish and lightweight Tmux plumbing (`sessionizer`, `palette`, `spf-editor` fallback prompt); `zoxide` owns directory frecency (`zoxide init fish --cmd cd`), queried strictly read-only (`zoxide query -l`) to append deduplicated trailing suggestions in `sessionizer` without mutating `db.zo`.

## Consequences

- Tmux `@vim_navigator_pattern` explicitly forwards `C-h/j/k/l` to `tv` so `tv` navigation/help/layout chords work inside Tmux panes.
- Missing optional tools (such as `tv` on minimal RHEL SSH hosts) fall back cleanly to `fzf` or POSIX shell primitives.

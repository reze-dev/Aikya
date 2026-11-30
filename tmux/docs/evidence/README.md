# Terminal evidence

These are **real, byte-accurate terminal captures** of the configuration, not
mockups. Each capture is 120×30 and includes the native statusline.

## How they were made

`scripts/capture` starts two isolated tmux servers:

1. an **inner** server running this configuration, displaying a bat-rendered
   Go file with the generated `tmux-dark` / `tmux-light` theme;
2. an **outer** server whose only pane runs a real `tmux attach` client for the
   inner server.

Capturing the outer pane therefore captures exactly what the inner client
draws — pane content **and** statusline — with ANSI truecolor escapes intact.
The live server is never touched.

## Files

| File | Contents |
|------|----------|
| `session-dark.ansi` | full dark screen with SGR/truecolor escapes |
| `session-light.ansi` | full light screen with SGR/truecolor escapes |
| `session-dark.txt` | plain-text version (colors stripped) |
| `session-light.txt` | plain-text version (colors stripped) |

## Viewing

```bash
less -R docs/evidence/session-dark.ansi     # renders colors in-place
less -R docs/evidence/session-light.ansi
cat docs/evidence/session-dark.txt          # readable without escapes
```

Palette proof from the captures:

- dark statusline background: `\e[48;2;25;23;36m` = `#191724`
- light statusline background: `\e[48;2;250;244;237m` = `#faf4ed`

Regenerate with:

```bash
~/.config/tmux/scripts/capture
```

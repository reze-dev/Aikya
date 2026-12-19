{
  mkShell,
  rustc,
  cargo,
  clippy,
  rustfmt,
  rust-analyzer,
  pkg-config,
  sqlite,
  git,
  tmux,
  fish,
  python3,
  shellcheck,
  alejandra,
}:
mkShell {
  packages = [
    rustc
    cargo
    clippy
    rustfmt
    rust-analyzer
    pkg-config
    sqlite
    git
    tmux
    fish
    python3
    shellcheck
    alejandra
  ];

  RUST_BACKTRACE = "1";
}

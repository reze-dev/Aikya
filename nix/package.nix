{
  lib,
  rustPlatform,
  installShellFiles,
  pkg-config,
  makeBinaryWrapper,
  sqlite,
  git,
  tmux,
  src ? lib.cleanSourceWith {
    src = ../.;
    filter = path: type:
      let
        rel = lib.removePrefix (toString ../. + "/") (toString path);
      in
      (lib.cleanSourceFilter path type)
      && !(lib.hasPrefix ".git" rel)
      && !(lib.hasPrefix "target" rel)
      && !(lib.hasPrefix ".scratch" rel)
      && !(lib.hasPrefix "nvim/assets" rel)
      && !(lib.hasSuffix ".aikya.db" rel)
      && !(lib.hasSuffix ".aikya.db-wal" rel)
      && !(lib.hasSuffix ".aikya.db-shm" rel);
  },
}:
rustPlatform.buildRustPackage {
  pname = "aikya";
  version = "0.1.0";

  inherit src;

  cargoLock.lockFile = ../Cargo.lock;

  nativeBuildInputs = [
    installShellFiles
    pkg-config
    makeBinaryWrapper
  ];

  buildInputs = [
    sqlite
  ];

  nativeCheckInputs = [
    git
    tmux
  ];

  postInstall = ''
    installShellCompletion --cmd aikya \
      --fish <($out/bin/aikya completion fish) \
      --bash <($out/bin/aikya completion bash) \
      --zsh <($out/bin/aikya completion zsh) \
      --zsh <($out/bin/aikya completion zsh)

    mkdir -p $out/share/aikya
    for dir in tmux fish television kitty superfile bat btop glow k9s tealdeer git templates registry scripts; do
      if [ -e "$src/$dir" ]; then
        cp -r "$src/$dir" "$out/share/aikya/$dir"
      fi
    done
    if [ -e "$src/starship.toml" ]; then
      cp "$src/starship.toml" "$out/share/aikya/starship.toml"
    fi
    if [ -d "$src/nvim/lua" ]; then
      mkdir -p "$out/share/aikya/nvim"
      cp "$src/nvim/init.lua" "$out/share/aikya/nvim/init.lua"
      cp -r "$src/nvim/lua" "$out/share/aikya/nvim/lua"
    fi

    wrapProgram "$out/bin/aikya" \
      --set-default AIKYA_SHARE_DIR "$out/share/aikya"
  '';

  meta = {
    description = "Zero-daemon project lifecycle, workspace, and toolchain orchestrator";
    homepage = "https://github.com/aikya/aikya";
    license = lib.licenses.mit;
    mainProgram = "aikya";
    platforms = lib.platforms.linux;
  };
}

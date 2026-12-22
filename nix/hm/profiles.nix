{ config, lib, ... }:
let
  cfg = config.programs.aikya;
  p = cfg.profile;
  isDev = p == "dev" || p == "full";
  isPlatform = p == "platform" || p == "full";
  isFull = p == "full";
in
{
  config = lib.mkIf cfg.enable {
    programs.aikya = {
      shell.fish.enable = lib.mkDefault true;
      workspace.tmux.enable = lib.mkDefault true;
      keybindings.enable = lib.mkDefault true;

      editor.enable = lib.mkDefault isDev;
      git.enable = lib.mkDefault isDev;
      git.delta.enable = lib.mkDefault isDev;
      git.difftastic.enable = lib.mkDefault isDev;

      tools = {
        core.enable = lib.mkDefault true;
        tealdeer.enable = lib.mkDefault (p != "minimal");
      };

      discovery.fzf.enable = lib.mkDefault (isDev || isPlatform);
      discovery.zoxide.enable = lib.mkDefault isDev;
      discovery.television.enable = lib.mkDefault (isPlatform || isFull);

      toolchains = {
        rust.enable = lib.mkDefault isDev;
        zig.enable = lib.mkDefault isDev;
        go.enable = lib.mkDefault isDev;
        cpp.enable = lib.mkDefault isDev;
        python.enable = lib.mkDefault isDev;
      };

      platform = {
        enable = lib.mkDefault isPlatform;
        kubectl.enable = lib.mkDefault isPlatform;
        helm.enable = lib.mkDefault isPlatform;
        k9s.enable = lib.mkDefault isPlatform;
        btop.enable = lib.mkDefault isPlatform;
      };

      terminal.kitty.enable = lib.mkDefault isFull;
      files.superfile.enable = lib.mkDefault isFull;
      theme = {
        switch.enable = lib.mkDefault isFull;
        starship.enable = lib.mkDefault isFull;
        bat.enable = lib.mkDefault isFull;
        btop.enable = lib.mkDefault (isPlatform || isFull);
        glow.enable = lib.mkDefault isFull;
      };
      notes.enable = lib.mkDefault isFull;
    };
  };
}

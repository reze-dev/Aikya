{
  nvf ? null,
  base46Src ? null,
  aikyaDefaultPkg ? null,
  flakeSrc ? ../..,
}:
{ config, lib, pkgs, ... }:
let
  cfg = config.programs.aikya;
  nvfHelpers = import ../nvf/default.nix { inherit lib; };

  nvfBuilder =
    {
      pkgs,
      src ? flakeSrc,
      appName ? "aikya-nvim",
      themeVariant ? "dark",
      viAlias ? false,
      vimAlias ? false,
      panelAsset ? null,
      toolchains ? { },
    }:
    if nvf != null then
      nvfHelpers.mkNeovim {
        inherit
          pkgs
          nvf
          src
          appName
          base46Src
          themeVariant
          viAlias
          vimAlias
          panelAsset
          toolchains
          ;
      }
    else
      throw ''
        programs.aikya.editor.nvfParity = true requires the NVF flake input,
        or pass an explicit `programs.aikya.editor.package`.
      '';

  resolvedEditorPkg =
    if cfg.editor.package != null then
      cfg.editor.package
    else if cfg.editor.nvfParity then
      (nvfBuilder {
        inherit pkgs;
        src = cfg.src;
        appName = cfg.editor.appName;
        themeVariant = cfg.theme.variant;
        viAlias = cfg.editor.viAlias;
        vimAlias = cfg.editor.vimAlias;
        panelAsset = cfg.editor.dashboard.panelAsset;
        toolchains = {
          rust = cfg.toolchains.rust.enable;
          zig = cfg.toolchains.zig.enable;
          go = cfg.toolchains.go.enable;
          cpp = cfg.toolchains.cpp.enable;
          python = cfg.toolchains.python.enable;
        };
      }).neovim
    else
      pkgs.neovim;

  isValidRootPath =
    p:
    p != ""
    && (lib.hasPrefix "/" p || lib.hasPrefix "~/" p || lib.hasPrefix "$HOME/" p);
in
{
  imports = [
    (import ./options.nix {
      inherit
        aikyaDefaultPkg
        flakeSrc
        ;
    })
    ./profiles.nix
    ./theme.nix
    ./shell.nix
  ];

  config = lib.mkIf cfg.enable {
    assertions = [
      {
        assertion = lib.all isValidRootPath cfg.workspace.projectRoots;
        message = "programs.aikya.workspace.projectRoots entries must be non-empty paths starting with `/`, `~/`, or `$HOME/` (no relative paths).";
      }
      {
        assertion = lib.all isValidRootPath cfg.notes.vaults;
        message = "programs.aikya.notes.vaults entries must be non-empty paths starting with `/`, `~/`, or `$HOME/`.";
      }
      {
        assertion = lib.all isValidRootPath cfg.notes.projects;
        message = "programs.aikya.notes.projects entries must be non-empty paths starting with `/`, `~/`, or `$HOME/`.";
      }
    ];

    home.packages = lib.optional cfg.editor.enable resolvedEditorPkg;

    home.sessionVariables = lib.mkIf (cfg.editor.enable && cfg.editor.defaultEditor) {
      EDITOR = lib.mkDefault "nvim";
    };
  };
}

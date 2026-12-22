{
  aikyaDefaultPkg ? null,
  flakeSrc ? ../..,
}:
{ lib, pkgs, ... }:
let
  inherit (lib) mkOption mkEnableOption types;
  cfgSrc = flakeSrc;
in
{
  options.programs.aikya = {
    enable = mkEnableOption "AIKYA declarative developer workspace";

    profile = mkOption {
      type = types.enum [ "minimal" "dev" "platform" "full" ];
      default = "minimal";
      description = ''
        Preset capability tier:
        - minimal: aikya CLI, Tmux, Fish, Keybinding Registry reference
        - dev: minimal plus NVF Neovim, Git, delta, fzf, zoxide, toolchains
        - platform: minimal plus Kubernetes/ops CLI tools, television, btop
        - full: dev + platform + Kitty, tv, superfile, Starship, glow, bat, theme switch, notes
      '';
    };

    package = mkOption {
      type = types.package;
      default =
        if aikyaDefaultPkg != null
        then aikyaDefaultPkg
        else pkgs.callPackage ../package.nix { src = cfgSrc; };
      defaultText = lib.literalExpression "pkgs.aikya";
      description = "The AIKYA CLI + runtime share bundle package.";
    };

    src = mkOption {
      type = types.path;
      default = cfgSrc;
      description = "Source repository root providing config templates and scripts.";
    };

    shell = {
      fish = {
        enable = mkOption {
          type = types.bool;
          default = true;
          description = "Configure Fish shell integration with AIKYA functions, completions, and hooks.";
        };

        package = mkOption {
          type = types.package;
          default = pkgs.fish;
          defaultText = lib.literalExpression "pkgs.fish";
          description = "Fish package whose binary path is propagated to Tmux, Kitty, and scripts (D-15).";
        };
      };
    };

    workspace = {
      tmux = {
        enable = mkOption {
          type = types.bool;
          default = true;
          description = "Configure Tmux workspace layouts, scripts, statusline, and keybindings.";
        };

        package = mkOption {
          type = types.package;
          default = pkgs.tmux;
          defaultText = lib.literalExpression "pkgs.tmux";
          description = "Tmux package installed when workspace.tmux.enable is true.";
        };
      };

      projectRoots = mkOption {
        type = types.listOf types.str;
        default = [ ];
        example = [ "~/Projects" "~/Work" ];
        description = ''
          Host-agnostic list of project discovery roots written into ~/.config/aikya/config.json.
          Relative paths or hardcoded foreign usernames must not be used.
        '';
      };

      maxDepth = mkOption {
        type = types.ints.positive;
        default = 2;
        description = "Maximum directory scan depth under projectRoots.";
      };

      startup = mkOption {
        type = types.enum [ "attach" "picker" "shell" ];
        default = "attach";
        description = "Workspace startup policy.";
      };
    };

    terminal = {
      kitty = {
        enable = mkOption {
          type = types.bool;
          default = false;
          description = "Configure Kitty terminal with parameterized Fish launch and Rosé Pine active theme.";
        };

        package = mkOption {
          type = types.package;
          default = pkgs.kitty;
          defaultText = lib.literalExpression "pkgs.kitty";
          description = "Kitty terminal package.";
        };
      };
    };

    editor = {
      enable = mkOption {
        type = types.bool;
        default = false;
        description = "Install and integrate AIKYA Neovim parity configuration.";
      };

      nvfParity = mkOption {
        type = types.bool;
        default = true;
        description = "Use Nix-managed NVF parity Neovim (bundled grammars + zero runtime vim.pack/Mason installs).";
      };

      appName = mkOption {
        type = types.str;
        default = "aikya-nvim";
        description = "NVIM_APPNAME isolation identifier (defaults to pilot 'aikya-nvim' leaving ~/.config/nvim untouched).";
      };

      defaultEditor = mkOption {
        type = types.bool;
        default = false;
        description = "Set EDITOR=nvim via Home Manager sessionVariables (off by default to protect existing pilot config).";
      };

      viAlias = mkOption {
        type = types.bool;
        default = false;
        description = "Expose vi alias pointing to the managed Neovim package.";
      };

      vimAlias = mkOption {
        type = types.bool;
        default = false;
        description = "Expose vim alias pointing to the managed Neovim package.";
      };

      package = mkOption {
        type = types.nullOr types.package;
        default = null;
        description = "Explicit Neovim/NVF package override; null builds AIKYA NVF parity package when nvfParity = true.";
      };

      dashboard = {
        panelAsset = mkOption {
          type = types.nullOr types.path;
          default = null;
          description = "Optional consumer-supplied PNG asset for the Neovim dashboard panel (R-05).";
        };
      };
    };

    discovery = {
      television = {
        enable = mkOption {
          type = types.bool;
          default = false;
          description = "Enable Television fuzzy-finder configuration and AIKYA cable channels.";
        };

        package = mkOption {
          type = types.package;
          default = pkgs.television;
          defaultText = lib.literalExpression "pkgs.television";
          description = "Television package.";
        };
      };

      fzf = {
        enable = mkOption {
          type = types.bool;
          default = false;
          description = "Enable fzf package for interactive pickers and Fish Alt-C integration.";
        };

        package = mkOption {
          type = types.package;
          default = pkgs.fzf;
          defaultText = lib.literalExpression "pkgs.fzf";
          description = "fzf package.";
        };
      };

      zoxide = {
        enable = mkOption {
          type = types.bool;
          default = false;
          description = "Enable zoxide frecent directory jumper.";
        };

        package = mkOption {
          type = types.package;
          default = pkgs.zoxide;
          defaultText = lib.literalExpression "pkgs.zoxide";
          description = "zoxide package.";
        };
      };
    };

    files = {
      superfile = {
        enable = mkOption {
          type = types.bool;
          default = false;
          description = "Configure superfile file manager and hotkeys.";
        };

        package = mkOption {
          type = types.package;
          default = pkgs.superfile;
          defaultText = lib.literalExpression "pkgs.superfile";
          description = "superfile package.";
        };
      };
    };

    git = {
      enable = mkOption {
        type = types.bool;
        default = false;
        description = "Install AIKYA non-personal Git defaults (personal identity stays in unmanaged ~/.gitconfig.local).";
      };

      delta.enable = mkOption {
        type = types.bool;
        default = false;
        description = "Install delta and enable git-delta integration when git.enable is true.";
      };

      difftastic.enable = mkOption {
        type = types.bool;
        default = false;
        description = "Install difftastic (difft) even when programs.aikya.git.enable is false.";
      };
    };

    tools = {
      core.enable = mkOption {
        type = types.bool;
        default = true;
        description = "Install core companion CLI tools (fd, ripgrep, eza, jq).";
      };

      tealdeer.enable = mkOption {
        type = types.bool;
        default = false;
        description = "Install tealdeer (tldr) and its config independently of profile or git settings.";
      };
    };

    theme = {
      variant = mkOption {
        type = types.enum [ "dark" "light" ];
        default = "dark";
        description = "Default Rosé Pine polarity (`dark` = Rosé Pine Main, `light` = Rosé Pine Dawn).";
      };

      switch.enable = mkOption {
        type = types.bool;
        default = false;
        description = ''
          When true, keep mutable runtime theme targets writable outside /nix/store (D-06/D-07)
          so `theme-switch` and `aikya theme set` can update them without symlink errors.
          When false, emit declarative immutable symlinks matching `theme.variant`.
        '';
      };

      starship.enable = mkOption {
        type = types.bool;
        default = false;
        description = "Configure Starship prompt with AIKYA starship.toml.";
      };

      bat.enable = mkOption {
        type = types.bool;
        default = false;
        description = "Configure bat with Rosé Pine dark/light tmThemes.";
      };

      btop.enable = mkOption {
        type = types.bool;
        default = false;
        description = "Install btop system monitor with Rosé Pine theme support.";
      };

      glow.enable = mkOption {
        type = types.bool;
        default = false;
        description = "Configure glow markdown viewer.";
      };
    };

    keybindings = {
      enable = mkOption {
        type = types.bool;
        default = true;
        description = "Install keybinding registry reference and keybinds-check validation helper.";
      };
    };

    notes = {
      enable = mkOption {
        type = types.bool;
        default = false;
        description = "Enable notes picker/vault configuration without managing user note content.";
      };

      vaults = mkOption {
        type = types.listOf types.str;
        default = [ ];
        example = [ "~/Notes" ];
        description = "User note vault paths kept outside /nix/store.";
      };

      projects = mkOption {
        type = types.listOf types.str;
        default = [ ];
        description = "Optional project note roots.";
      };

      launcher = mkOption {
        type = types.enum [ "tv" "fzf" ];
        default = "tv";
        description = "Preferred interactive picker backend for notes.";
      };
    };

    toolchains = {
      rust.enable = mkOption { type = types.bool; default = false; description = "Enable Rust toolchain support."; };
      zig.enable = mkOption { type = types.bool; default = false; description = "Enable Zig toolchain support."; };
      go.enable = mkOption { type = types.bool; default = false; description = "Enable Go toolchain support."; };
      cpp.enable = mkOption { type = types.bool; default = false; description = "Enable C/C++ toolchain support."; };
      python.enable = mkOption { type = types.bool; default = false; description = "Enable Python toolchain support."; };
    };

    platform = {
      enable = mkOption {
        type = types.bool;
        default = false;
        description = "Enable platform/SRE read-only helper tooling and Fish wrappers.";
      };

      kubectl.enable = mkOption { type = types.bool; default = false; description = "Include kubectl."; };
      helm.enable = mkOption { type = types.bool; default = false; description = "Include kubernetes-helm."; };
      k9s.enable = mkOption { type = types.bool; default = false; description = "Include k9s."; };
      btop.enable = mkOption { type = types.bool; default = false; description = "Include btop."; };
    };

    ai = {
      launch.enable = mkOption {
        type = types.bool;
        default = false;
        description = "Expose ai-launch tmux wrapper without modifying provider credentials or configs.";
      };
    };

    config = {
      extraSettings = mkOption {
        type = types.attrsOf types.anything;
        default = { };
        description = "Extra attribute set deep-merged into generated ~/.config/aikya/config.json.";
      };
    };
  };
}

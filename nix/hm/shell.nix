{ config, lib, pkgs, ... }:
let
  cfg = config.programs.aikya;
  src = cfg.src;

  fishPkg = cfg.shell.fish.package;
  fishBin = "${fishPkg}/bin/fish";
  effectiveShell =
    if cfg.shell.fish.enable
    then fishBin
    else "${pkgs.bashInteractive}/bin/bash";

  anyToolchain =
    cfg.toolchains.rust.enable
    || cfg.toolchains.zig.enable
    || cfg.toolchains.go.enable
    || cfg.toolchains.cpp.enable
    || cfg.toolchains.python.enable;

  # Patch hardcoded /usr/bin/fish (D-15) across tmux conf & kitty-shell while keeping
  # every sibling layout/script/template path intact.
  patchedTmuxDir = pkgs.runCommand "aikya-tmux-bundle" { } ''
    mkdir -p "$out"
    cp -r "${src}/tmux/conf" "$out/conf"
    cp -r "${src}/tmux/layouts" "$out/layouts"
    cp -r "${src}/tmux/scripts" "$out/scripts"
    chmod -R u+w "$out"

    for f in "$out/conf/core.conf" "$out/conf/keymaps.conf"; do
      if [ -f "$f" ]; then
        substituteInPlace "$f" --replace-quiet "/usr/bin/fish" "${effectiveShell}"
      fi
    done

    for s in "$out/scripts/"*; do
      case "$s" in
        *.lua|*.sh) chmod 0644 "$s" ;;
        *) [ -f "$s" ] && chmod 0755 "$s" ;;
      esac
    done
  '';

  patchedKittyShell = pkgs.runCommand "aikya-kitty-shell" { } ''
    cp "${src}/kitty/kitty-shell" "$out"
    chmod +w "$out"
    substituteInPlace "$out" --replace-quiet "/usr/bin/fish" "${effectiveShell}"
    chmod 0755 "$out"
  '';

  gitIgnoreLines = lib.filter (l: l != "") (lib.splitString "\n" (builtins.readFile "${src}/git/ignore"));

  keybindingHelperPkg = lib.optional cfg.keybindings.enable (pkgs.writeShellScriptBin "aikya-keybinds-check" ''
    exec "${pkgs.python3}/bin/python3" "${cfg.package}/share/aikya/scripts/keybinds-check" "$@"
  '');

  aiLaunchPkg = lib.optional (cfg.ai.launch.enable && cfg.workspace.tmux.enable) (pkgs.writeShellScriptBin "aikya-ai-launch" ''
    export TMUX_CONF="''${TMUX_CONF:-''${XDG_CONFIG_HOME:-$HOME/.config}/tmux}"
    exec "${cfg.package}/share/aikya/tmux/scripts/ai-launch" "$@"
  '');

  btopEffective = cfg.theme.btop.enable || cfg.platform.btop.enable;
  tealdeerEffective = cfg.tools.tealdeer.enable || cfg.discovery.television.enable;
  difftasticEffective = cfg.git.enable || cfg.git.difftastic.enable;

  toolchainPackages =
    (lib.optionals cfg.toolchains.rust.enable (with pkgs; [ rustc cargo rustfmt clippy ]))
    ++ (lib.optionals cfg.toolchains.zig.enable [ pkgs.zig ])
    ++ (lib.optionals cfg.toolchains.go.enable [ pkgs.go ])
    ++ (lib.optionals cfg.toolchains.cpp.enable (with pkgs; [ clang-tools cmake ]))
    ++ (lib.optionals cfg.toolchains.python.enable (with pkgs; [ python3 ruff uv ]));

  platformPackages =
    (lib.optional cfg.platform.kubectl.enable pkgs.kubectl)
    ++ (lib.optional cfg.platform.helm.enable pkgs.kubernetes-helm)
    ++ (lib.optional cfg.platform.k9s.enable pkgs.k9s);

  declarativeConfig = lib.recursiveUpdate {
    version = 1;
    profile = cfg.profile;
    workspace = {
      tmux = cfg.workspace.tmux.enable;
      project_roots = cfg.workspace.projectRoots;
      max_depth = cfg.workspace.maxDepth;
      startup = cfg.workspace.startup;
    };
    editor = {
      enabled = cfg.editor.enable;
      nvf_parity = cfg.editor.nvfParity;
      app_name = cfg.editor.appName;
    };
    discovery = {
      television = cfg.discovery.television.enable;
      fzf = cfg.discovery.fzf.enable;
      zoxide = cfg.discovery.zoxide.enable;
    };
    theme = {
      variant = cfg.theme.variant;
      switch_enabled = cfg.theme.switch.enable;
    };
    notes = {
      enabled = cfg.notes.enable;
      vaults = cfg.notes.vaults;
      projects = cfg.notes.projects;
      launcher = cfg.notes.launcher;
    };
    toolchains = {
      rust = cfg.toolchains.rust.enable;
      zig = cfg.toolchains.zig.enable;
      go = cfg.toolchains.go.enable;
      cpp = cfg.toolchains.cpp.enable;
      python = cfg.toolchains.python.enable;
    };
    platform = {
      enabled = cfg.platform.enable;
      kubectl = cfg.platform.kubectl.enable;
      helm = cfg.platform.helm.enable;
      k9s = cfg.platform.k9s.enable;
      btop = btopEffective;
    };
    ai = {
      launch_enabled = cfg.ai.launch.enable;
    };
  } cfg.config.extraSettings;
in
{
  config = lib.mkIf cfg.enable {
    home.packages =
      [ cfg.package ]
      ++ (lib.optional cfg.discovery.television.enable cfg.discovery.television.package)
      ++ (lib.optional cfg.discovery.fzf.enable cfg.discovery.fzf.package)
      ++ (lib.optional cfg.discovery.zoxide.enable cfg.discovery.zoxide.package)
      ++ (lib.optional cfg.files.superfile.enable cfg.files.superfile.package)
      ++ (lib.optional cfg.theme.starship.enable pkgs.starship)
      ++ (lib.optional cfg.theme.bat.enable pkgs.bat)
      ++ (lib.optional btopEffective pkgs.btop)
      ++ (lib.optional cfg.theme.glow.enable pkgs.glow)
      ++ (lib.optional tealdeerEffective pkgs.tealdeer)
      ++ (lib.optional difftasticEffective pkgs.difftastic)
      ++ (lib.optional (!cfg.git.enable && cfg.git.delta.enable) pkgs.delta)
      ++ (lib.optionals cfg.tools.core.enable (with pkgs; [ fd ripgrep eza jq ]))
      ++ toolchainPackages
      ++ platformPackages
      ++ keybindingHelperPkg
      ++ aiLaunchPkg;

    home.sessionVariables = lib.mkMerge [
      {
        AIKYA_SHARE_DIR = "${cfg.package}/share/aikya";
      }
      (lib.mkIf (!cfg.theme.starship.enable) {
        AIKYA_MANAGE_STARSHIP = "0";
      })
      (lib.mkIf (cfg.notes.enable && cfg.notes.vaults != [ ]) {
        NOTES_DIR = lib.head cfg.notes.vaults;
      })
    ];

    # Fish shell configuration (fish/config.fish handles starship/zoxide/fzf safely;
    # mutable fish_variables and user.fish remain unmanaged).
    programs.fish = lib.mkIf cfg.shell.fish.enable {
      enable = true;
      package = fishPkg;
      shellInitLast = ''
        source "${src}/fish/config.fish"
      '';
    };

    xdg.configFile = lib.mkMerge [
      {
        # Declarative non-secret user workspace descriptor (mutable DB/state stay in XDG_STATE_HOME/project dirs).
        "aikya/config.json".text = builtins.toJSON declarativeConfig;
      }

      (lib.mkIf cfg.shell.fish.enable {
        "fish/functions/dev.fish".source = "${src}/fish/functions/dev.fish";
        "fish/functions/palette.fish".source = "${src}/fish/functions/palette.fish";
        "fish/completions/dev.fish".source = "${src}/fish/completions/dev.fish";
      })

      (lib.mkIf (cfg.shell.fish.enable && cfg.notes.enable) {
        "fish/functions/obsidian.fish".source = "${src}/fish/functions/obsidian.fish";
      })

      (lib.mkIf (cfg.shell.fish.enable && cfg.git.enable) {
        "fish/conf.d/aikya-git.fish".source = "${src}/fish/conf.d/aikya-git.fish";
      })

      (lib.mkIf (cfg.shell.fish.enable && (anyToolchain || cfg.profile == "dev" || cfg.profile == "full")) {
        "fish/conf.d/aikya-toolchains.fish".source = "${src}/fish/conf.d/aikya-toolchains.fish";
      })

      (lib.mkIf (cfg.shell.fish.enable && cfg.toolchains.rust.enable) {
        "fish/conf.d/rustup.fish".source = "${src}/fish/conf.d/rustup.fish";
      })

      (lib.mkIf (cfg.shell.fish.enable && cfg.platform.enable) {
        "fish/conf.d/aikya-devops.fish".source = "${src}/fish/conf.d/aikya-devops.fish";
      })

      # Tmux companion directories (scripts, layouts, conf fragments). tmux/tmux.conf itself
      # is owned exclusively by programs.tmux below (D-06 single-owner invariant).
      (lib.mkIf cfg.workspace.tmux.enable {
        "tmux/conf".source = "${patchedTmuxDir}/conf";
        "tmux/layouts".source = "${patchedTmuxDir}/layouts";
        "tmux/scripts".source = "${patchedTmuxDir}/scripts";
      })

      # Kitty shell wrapper (kitty.conf itself is owned exclusively by programs.kitty).
      (lib.mkIf cfg.terminal.kitty.enable {
        "kitty/kitty-shell" = {
          source = patchedKittyShell;
          executable = true;
        };
      })

      # Television config & channels (aikya-active.toml managed in theme.nix).
      (lib.mkIf cfg.discovery.television.enable {
        "television/config.toml".source = "${src}/television/config.toml";
        "television/cable".source = "${src}/television/cable";
      })

      # Superfile config & hotkeys (aikya-active.toml managed in theme.nix).
      (lib.mkIf cfg.files.superfile.enable {
        "superfile/config.toml".source = "${src}/superfile/config.toml";
        "superfile/hotkeys.toml".source = "${src}/superfile/hotkeys.toml";
      })

      # Tealdeer config
      (lib.mkIf tealdeerEffective {
        "tealdeer/config.toml".source = "${src}/tealdeer/config.toml";
      })

      # Keybinding registry reference (D-05)
      (lib.mkIf cfg.keybindings.enable {
        "aikya/registry/keybinds.toml".source = "${src}/registry/keybinds.toml";
      })
    ];

    # Tmux configuration owning ~/.config/tmux/tmux.conf + Nix-bundled plugins
    programs.tmux = lib.mkIf cfg.workspace.tmux.enable {
      enable = true;
      package = cfg.workspace.tmux.package;
      sensibleOnTop = false;
      prefix = "C-Space";
      shell = effectiveShell;
      terminal = "tmux-256color";
      escapeTime = 5;
      baseIndex = 1;
      keyMode = "vi";
      historyLimit = 100000;
      mouse = true;
      focusEvents = true;
      clock24 = true;
      plugins = with pkgs.tmuxPlugins; [
        {
          plugin = yank;
          extraConfig = ''
            set -g @yank_selection 'clipboard'
            set -g @yank_selection_mouse 'clipboard'
            set -g @yank_with_mouse off
          '';
        }
        {
          plugin = resurrect;
          extraConfig = ''
            set -g @resurrect-strategy-nvim 'session'
            set -g @resurrect-capture-pane-contents 'off'
            set -g @resurrect-dir "$HOME/.local/share/tmux/resurrect"
          '';
        }
        {
          plugin = continuum;
          extraConfig = ''
            set -g @continuum-restore 'off'
            set -g @continuum-save-interval '15'
            set -g @continuum-boot 'off'
          '';
        }
        {
          plugin = vim-tmux-navigator;
          extraConfig = ''
            set -g @vim_navigator_mapping_left "C-h"
            set -g @vim_navigator_mapping_right "C-l"
            set -g @vim_navigator_mapping_up "C-k"
            set -g @vim_navigator_mapping_down "C-j"
            set -g @vim_navigator_mapping_prev ""
            set -g @vim_navigator_disable_when_zoomed '1'
            set -g @vim_navigator_pattern '(\S+/)?g?\.?(view|l?n?vim?x?|fzf|tv|ssh)(diff)?(-wrapped)?'
          '';
        }
      ];
      extraConfig = ''
        if-shell '[ -z "''${TMUX_CONF:-}" ]' 'set-environment -g TMUX_CONF "$HOME/.config/tmux"'

        source-file -q ~/.config/tmux/conf/core.conf
        source-file -q ~/.config/tmux/conf/terminal.conf
        source-file -q ~/.config/tmux/conf/options.conf
        source-file -q ~/.config/tmux/themes/palette.conf

        if-shell '[ -f "$HOME/.config/tmux/themes/active.theme" ]' {
          source-file -q ~/.config/tmux/themes/active.theme
        } {
          source-file -q ~/.config/tmux/themes/dark.conf
        }

        if-shell '[ ! -f "''${XDG_CACHE_HOME:-$HOME/.cache}/aikya/theme/palette.env" ] && [ -x "''${TMUX_CONF:-$HOME/.config/tmux}/scripts/theme-gen" ]' \
          'run-shell -b "''${TMUX_CONF}/scripts/theme-gen ${cfg.theme.variant}"'

        source-file -q ~/.config/tmux/conf/keymaps.conf
        source-file -q ~/.config/tmux/conf/keymaps-git.conf
        source-file -q ~/.config/tmux/conf/keymaps-notes.conf
        source-file -q ~/.config/tmux/conf/navigation.conf
        source-file -q ~/.config/tmux/conf/sessions.conf
        source-file -q ~/.config/tmux/conf/clipboard.conf
        source-file -q ~/.config/tmux/conf/statusline.conf
        source-file -q ~/.config/tmux/conf/hooks.conf

        set -g default-shell "${effectiveShell}"
        set -g default-command "exec ${effectiveShell}"
      '';
    };

    # Kitty configuration owning ~/.config/kitty/kitty.conf with parameterized Fish launch (D-15)
    programs.kitty = lib.mkIf cfg.terminal.kitty.enable {
      enable = true;
      package = cfg.terminal.kitty.package;
      font = {
        name = lib.mkDefault "Mono Lisa";
        size = lib.mkDefault 14.0;
      };
      settings = {
        bold_font = lib.mkDefault "auto";
        italic_font = lib.mkDefault "auto";
        bold_italic_font = lib.mkDefault "auto";
        allow_remote_control = lib.mkDefault "no";
        shell = "$HOME/.config/kitty/kitty-shell";
      };
      keybindings = {
        "kitty_mod+f10" = "launch --type=os-window ${effectiveShell}";
        "kitty_mod+f12" = "launch --type=tab ${effectiveShell} -c \"dev --pick\"";
      };
      extraConfig = ''
        include active-theme.conf
      '';
    };

    # Git + Delta (HM 26.11 API using programs.git.settings & top-level programs.delta;
    # personal identity & credentials stay in unmanaged ~/.gitconfig.local).
    programs.git = lib.mkIf cfg.git.enable {
      enable = true;
      ignores = gitIgnoreLines;
      includes = [
        { path = "~/.cache/aikya/theme/delta.gitconfig"; }
        { path = "~/.gitconfig.local"; }
      ];
      settings = {
        init.defaultBranch = "main";
        core = {
          excludesfile = "~/.config/git/ignore";
          quotepath = false;
        };
        merge.conflictstyle = "zdiff3";
        diff = {
          algorithm = "histogram";
          colorMoved = "default";
          renames = "copies";
          tool = "difftastic";
        };
        difftool = {
          prompt = false;
          difftastic.cmd = ''difft "$LOCAL" "$REMOTE"'';
        };
        pager.difftool = true;
        rerere = {
          enabled = true;
          autoupdate = false;
        };
        pull.ff = "only";
        fetch.prune = true;
        push.default = "simple";
        rebase.autoStash = false;
        status.showUntrackedFiles = "all";
        alias = {
          dft = "-c diff.external=difft diff";
          dlog = "-c diff.external=difft log -p --ext-diff";
          dshow = "-c diff.external=difft show --ext-diff";
          st = "status -sb";
          lg = "log --oneline --graph --decorate -30";
          wt = "worktree list";
        };
      };
    };

    programs.delta = lib.mkIf (cfg.git.enable && cfg.git.delta.enable) {
      enable = true;
      enableGitIntegration = true;
      options = {
        navigate = true;
        side-by-side = true;
        line-numbers = true;
        hyperlinks = true;
        tabs = 4;
      };
    };
  };
}

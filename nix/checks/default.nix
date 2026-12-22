{
  pkgs,
  lib,
  nixosSystem,
  system,
  src,
  corePkg,
  nvfNeovim,
  appDefault,
  hmModule,
  nixosModule,
  home-manager,
  ...
}:
let
  mkHmEval =
    extraModules:
    home-manager.lib.homeManagerConfiguration {
      inherit pkgs;
      modules = [
        hmModule
        {
          home = {
            username = "aikya-ci";
            homeDirectory = "/var/lib/aikya-ci";
            stateVersion = "25.11";
          };
        }
      ] ++ extraModules;
    };

  hmBaseline = home-manager.lib.homeManagerConfiguration {
    inherit pkgs;
    modules = [
      {
        home = {
          username = "aikya-ci";
          homeDirectory = "/var/lib/aikya-ci";
          stateVersion = "25.11";
        };
      }
    ];
  };

  hmDisabled = mkHmEval [
    {
      programs.aikya.enable = false;
    }
  ];

  customFish = pkgs.fish;

  hmProfiles = lib.genAttrs [ "minimal" "dev" "platform" "full" ] (
    profile:
    mkHmEval [
      {
        programs.aikya = {
          enable = true;
          inherit profile;
          shell.fish.package = customFish;
          workspace.projectRoots = [ "~/Projects" ];
          theme.variant = if profile == "full" then "light" else "dark";
        };
      }
    ]
  );

  # Non-full static theme verification (theme.switch.enable = false)
  hmDevLightStatic = mkHmEval [
    {
      programs.aikya = {
        enable = true;
        profile = "dev";
        shell.fish.package = customFish;
        theme = {
          variant = "light";
          switch.enable = false;
        };
      };
    }
  ];

  # Host-owned git/editor/kitty coexistence verification (tools still install)
  hmDecoupledTools = mkHmEval [
    {
      programs.aikya = {
        enable = true;
        profile = "full";
        shell.fish.package = customFish;
        editor.enable = false;
        git.enable = false;
        terminal.kitty.enable = false;
        theme.bat.enable = false;
        theme.starship.enable = false;
        workspace.projectRoots = [ "~/Projects" ];
      };
    }
  ];

  nixosEval = nixosSystem {
    inherit system;
    modules = [
      home-manager.nixosModules.home-manager
      nixosModule
      {
        system.stateVersion = "25.11";
        boot.loader.systemd-boot.enable = false;
        boot.loader.grub.enable = false;
        fileSystems."/" = {
          device = "none";
          fsType = "tmpfs";
        };
        home-manager = {
          useGlobalPkgs = true;
          useUserPackages = true;
        };
        users.users.engineer = {
          isNormalUser = true;
        };
        programs.aikya.users.engineer = {
          enable = true;
          profile = "dev";
          workspace.projectRoots = [ "~/Projects" ];
        };
      }
    ];
  };

  hmEvalAssertions =
    let
      baselineCfg = hmBaseline.config;
      disabledCfg = hmDisabled.config;
      fullCfg = hmProfiles.full.config;
      devCfg = hmProfiles.dev.config;
      minCfg = hmProfiles.minimal.config;
      platCfg = hmProfiles.platform.config;

      pkgNames = cfg: map (p: p.pname or p.name or "") cfg.home.packages;
      forbiddenActiveThemeTargets = [
        "tmux/themes/active.theme"
        "kitty/active-theme.conf"
        "television/themes/aikya-active.toml"
        "superfile/theme/aikya-active.toml"
        "btop/themes/aikya-active.theme"
        "k9s/skins/aikya-active.yaml"
        "k9s/config.yaml"
      ];
      fullXdgFiles = builtins.attrNames fullCfg.xdg.configFile;
      devXdgFiles = builtins.attrNames devCfg.xdg.configFile;
      collidingFullTargets = builtins.filter (t: builtins.elem t fullXdgFiles) forbiddenActiveThemeTargets;

      nixosUserCfg = nixosEval.config.home-manager.users.engineer.programs.aikya;
      decoupledCfg = hmDecoupledTools.config;
      decoupledPkgs = pkgNames decoupledCfg;
      hasPkg = name: pkgsList: builtins.any (p: p == name || lib.hasPrefix "${name}-" p) pkgsList;
    in
    assert builtins.attrNames disabledCfg.xdg.configFile == builtins.attrNames baselineCfg.xdg.configFile;
    assert builtins.attrNames disabledCfg.home.file == builtins.attrNames baselineCfg.home.file;
    assert builtins.attrNames disabledCfg.xdg.stateFile == builtins.attrNames baselineCfg.xdg.stateFile;
    assert pkgNames disabledCfg == pkgNames baselineCfg;
    assert !disabledCfg.programs.fish.enable;
    assert !disabledCfg.programs.tmux.enable;
    assert !disabledCfg.programs.kitty.enable;
    assert !disabledCfg.programs.git.enable;

    assert minCfg.programs.fish.enable && minCfg.programs.tmux.enable;
    assert !minCfg.programs.aikya.editor.enable;
    assert platCfg.programs.aikya.platform.k9s.enable && platCfg.programs.aikya.discovery.television.enable;
    assert devCfg.programs.aikya.editor.enable && devCfg.programs.git.enable && devCfg.programs.delta.enable;
    assert !builtins.elem "nvim/init.lua" devXdgFiles;
    assert fullCfg.programs.kitty.enable && fullCfg.programs.aikya.theme.switch.enable;
    assert collidingFullTargets == [ ];
    assert hmDevLightStatic.config.xdg.configFile."tmux/themes/active.theme".text != "";
    assert fullCfg.programs.tmux.shell == "${customFish}/bin/fish";
    assert builtins.unsafeDiscardStringContext (
      fullCfg.programs.kitty.keybindings."kitty_mod+f10" or ""
    ) == "launch --type=os-window ${builtins.unsafeDiscardStringContext "${customFish}/bin/fish"}";
    assert nixosUserCfg.enable && nixosUserCfg.profile == "dev";
    assert !decoupledCfg.programs.git.enable && !decoupledCfg.programs.delta.enable;
    assert hasPkg "fd" decoupledPkgs;
    assert hasPkg "ripgrep" decoupledPkgs;
    assert hasPkg "eza" decoupledPkgs;
    assert hasPkg "jq" decoupledPkgs;
    assert hasPkg "delta" decoupledPkgs;
    assert hasPkg "difftastic" decoupledPkgs;
    assert hasPkg "tealdeer" decoupledPkgs;
    {
      minimalTmuxConf = minCfg.xdg.configFile."tmux/tmux.conf".text;
      fullKittyConf = fullCfg.xdg.configFile."kitty/kitty.conf".text;
      fullConfigJson = fullCfg.xdg.configFile."aikya/config.json".text;
      devConfigJson = devCfg.xdg.configFile."aikya/config.json".text;
      staticActiveTheme = hmDevLightStatic.config.xdg.configFile."tmux/themes/active.theme".text;
      staticNvimState = hmDevLightStatic.config.xdg.stateFile."aikya-nvim/base46-theme".text;
    };
in
{
  core = corePkg;

  clippy = corePkg.overrideAttrs (old: {
    pname = "aikya-clippy";
    nativeBuildInputs = (old.nativeBuildInputs or [ ]) ++ [ pkgs.clippy ];
    doCheck = false;
    doInstallCheck = false;
    outputs = [ "out" ];
    buildPhase = ''
      runHook preBuild
      cargo clippy --workspace --all-targets --locked --offline -- -D warnings
      runHook postBuild
    '';
    installPhase = ''
      mkdir -p "$out"
      touch "$out/clippy-passed"
    '';
  });

  keybinds-check =
    pkgs.runCommand "aikya-keybinds-check"
      {
        nativeBuildInputs = [ pkgs.python3 ];
      }
      ''
        cp -r "${src}" "$TMPDIR/src"
        chmod -R u+w "$TMPDIR/src"
        cd "$TMPDIR/src"
        python3 ./scripts/keybinds-check --check --verify-configs
        touch "$out"
      '';

  shell-syntax =
    pkgs.runCommand "aikya-shell-syntax-check"
      {
        nativeBuildInputs = [
          pkgs.fish
          pkgs.bash
          pkgs.ripgrep
        ];
      }
      ''
        HOME="$TMPDIR/home"
        mkdir -p "$HOME"
        for f in $(find "${src}/fish" -type f -name '*.fish' | sort); do
          fish -N -n "$f"
        done

        for s in "${src}/tmux/scripts/"* "${src}/kitty/kitty-shell" "${src}/tmux/ssh-window"; do
          case "$s" in
            *.lua) ;;
            *) bash -n "$s" ;;
          esac
        done

        test -s "${corePkg}/share/fish/vendor_completions.d/aikya.fish"
        test -s "${corePkg}/share/bash-completion/completions/aikya.bash"
        test -s "${corePkg}/share/zsh/site-functions/_aikya"
        test -x "${corePkg}/share/aikya/tmux/scripts/aikya-hub"
        test -x "${corePkg}/share/aikya/tmux/scripts/aikya-tv"
        test -f "${corePkg}/share/aikya/tmux/themes/active.theme"
        test -f "${corePkg}/share/aikya/television/cable/aikya-issues.toml"

        # Host-agnostic check on flake.nix and nix/ (no hardcoded home paths)
        _home_pat="/""home/"
        if rg -n "$_home_pat" "${src}/flake.nix" "${src}/nix"; then
          echo "ERROR: hardcoded $_home_pat path found in Nix files" >&2
          exit 1
        fi
        touch "$out"
      '';

  hm-eval =
    pkgs.runCommand "aikya-hm-eval-check"
      {
        nativeBuildInputs = [ pkgs.jq ];
      }
      ''
        mkdir -p "$out"
        printf '%s' ${lib.escapeShellArg hmEvalAssertions.minimalTmuxConf} > "$out/minimal-tmux.conf"
        printf '%s' ${lib.escapeShellArg hmEvalAssertions.fullKittyConf} > "$out/full-kitty.conf"
        printf '%s' ${lib.escapeShellArg hmEvalAssertions.fullConfigJson} > "$out/full-config.json"
        printf '%s' ${lib.escapeShellArg hmEvalAssertions.devConfigJson} > "$out/dev-config.json"
        printf '%s' ${lib.escapeShellArg hmEvalAssertions.staticActiveTheme} > "$out/static-active.theme"
        printf '%s' ${lib.escapeShellArg hmEvalAssertions.staticNvimState} > "$out/static-nvim-state"

        jq -e '.profile == "full" and .theme.switch_enabled == true' "$out/full-config.json" >/dev/null
        jq -e '.profile == "dev" and .editor.nvf_parity == true and .editor.app_name == "aikya-nvim"' "$out/dev-config.json" >/dev/null
        grep -q 'themes/light.conf' "$out/static-active.theme"
        grep -q 'rosepine-dawn' "$out/static-nvim-state"

        # Verify Fish/Bash/Zsh completions & staged Lane 4 runtime artifacts in core package
        test -s "${corePkg}/share/fish/vendor_completions.d/aikya.fish"
        test -s "${corePkg}/share/bash-completion/completions/aikya.bash"
        test -s "${corePkg}/share/zsh/site-functions/_aikya"
        test -x "${corePkg}/share/aikya/tmux/scripts/aikya-hub"
        test -x "${corePkg}/share/aikya/tmux/scripts/aikya-tv"
        test -f "${corePkg}/share/aikya/television/cable/aikya-issues.toml"
        test -f "${corePkg}/share/aikya/tmux/themes/active.theme"
      '';

  nvf-smoke =
    pkgs.runCommand "aikya-nvf-smoke"
      {
        nativeBuildInputs = [ nvfNeovim ];
      }
      ''
        export HOME="$TMPDIR/home"
        export XDG_CONFIG_HOME="$TMPDIR/cfg"
        export XDG_STATE_HOME="$TMPDIR/state"
        export XDG_DATA_HOME="$TMPDIR/data"
        export XDG_CACHE_HOME="$TMPDIR/cache"
        mkdir -p "$HOME" "$XDG_CONFIG_HOME" "$XDG_STATE_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME"

        cat > "$TMPDIR/smoke.lua" <<'LUA'
        assert(vim.g.aikya_nix == true, "expected vim.g.aikya_nix")
        assert(vim.v.errmsg == "", "unexpected startup errmsg: " .. tostring(vim.v.errmsg))
        local pack = require("core.pack")
        local stats = pack.stats()
        assert(stats.count >= 25, "expected >=25 managed plugin specs, got " .. tostring(stats.count))

        -- R-05: dashboard loads gracefully without bundled png assets
        local dash = require("core.dashboard")
        assert(type(dash.opts) == "table", "dashboard.opts missing")

        -- D-07: theme parity across base46 core.theme and michi_theme
        local theme = require("core.theme")
        assert(theme.apply("rosepine") == true, "core.theme.apply rosepine failed")
        assert(theme.apply("rosepine-dawn") == true, "core.theme.apply rosepine-dawn failed")
        local michi = require("michi_theme")
        assert(michi.apply("dark") == true, "michi_theme.apply dark failed")

        -- Core parity modules & Treesitter offline parsers
        for _, plug in ipairs({ "snacks.nvim", "oil.nvim", "harpoon2", "lualine.nvim", "bufferline.nvim", "which-key.nvim", "blink.cmp", "conform.nvim", "nvim-lint", "gitsigns.nvim" }) do
          assert(pack.load(plug), "failed loading plugin: " .. plug)
        end
        for _, lang in ipairs({ "lua", "rust", "nix", "go", "python", "zig" }) do
          local parsers = vim.api.nvim_get_runtime_file("parser/" .. lang .. ".*", false)
          assert(#parsers > 0, "missing bundled treesitter parser for " .. lang)
        end
        LUA

        nvim --headless -c "luafile $TMPDIR/smoke.lua" -c "qa!"
        touch "$out"
      '';

  app-run-isolated =
    pkgs.runCommand "aikya-app-run-isolated"
      { }
      ''
        export HOME="$TMPDIR/home"
        export XDG_CONFIG_HOME="$HOME/.config"
        export XDG_STATE_HOME="$TMPDIR/state"
        export XDG_DATA_HOME="$TMPDIR/data"
        export XDG_CACHE_HOME="$TMPDIR/cache"
        mkdir -p "$XDG_CONFIG_HOME/nvim" "$XDG_CONFIG_HOME/tmux"
        printf '%s\n' "-- sentinel-user-nvim" > "$XDG_CONFIG_HOME/nvim/init.lua"
        printf '%s\n' "# sentinel-user-tmux" > "$XDG_CONFIG_HOME/tmux/tmux.conf"

        "${appDefault.program}" --help >/dev/null
        "${appDefault.program}" >/dev/null

        grep -qx -- "-- sentinel-user-nvim" "$XDG_CONFIG_HOME/nvim/init.lua"
        grep -qx -- "# sentinel-user-tmux" "$XDG_CONFIG_HOME/tmux/tmux.conf"
        touch "$out"
      '';
}

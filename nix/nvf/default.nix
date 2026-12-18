{ lib ? null }:
let
  nvfModule = { config, lib, pkgs, ... }:
    let
      cfg = config.aikya;
      vp = pkgs.vimPlugins;

      base46Src =
        if cfg.base46Src != null
        then cfg.base46Src
        else pkgs.fetchFromGitHub {
          owner = "AvengeMedia";
          repo = "base46";
          rev = "b3beb806e1a5de9ea883b9968274dd908a50ce94";
          hash = "sha256-B/S9RO+WvAz6A+3PbxThE+uvXpFS0ogMTt9KoXyNi/o=";
        };

      base46Plugin = pkgs.vimUtils.buildVimPlugin {
        pname = "base46";
        version = "3.0-b3beb80";
        src = base46Src;
        doCheck = false;
      };

      defaultTheme =
        if cfg.theme.variant == "light"
        then "rosepine-dawn"
        else "rosepine";

      treesitterGrammars = with vp.nvim-treesitter.grammarPlugins; [
        bash
        c
        cmake
        cpp
        css
        diff
        dockerfile
        fish
        git_rebase
        gitcommit
        gitignore
        go
        gomod
        gosum
        gotmpl
        gowork
        hcl
        html
        javascript
        json
        json5
        llvm
        lua
        luadoc
        luap
        make
        markdown
        markdown_inline
        nix
        printf
        python
        query
        regex
        rust
        scss
        sql
        terraform
        toml
        tsx
        typescript
        vim
        vimdoc
        xml
        yaml
        zig
      ];

      baseExtraPackages = with pkgs; [
        ripgrep
        fd
        lua-language-server
        stylua
        nil
        shfmt
        shellcheck
        bash-language-server
        yaml-language-server
        yamllint
        taplo
        marksman
        prettier
      ];

      toolchainPackages =
        (lib.optionals cfg.toolchains.rust.enable (with pkgs; [
          rust-analyzer
          rustfmt
          lldb
        ]))
        ++ (lib.optionals cfg.toolchains.go.enable (with pkgs; [
          go
          gopls
          delve
          gofumpt
          golangci-lint
        ]))
        ++ (lib.optionals cfg.toolchains.zig.enable (with pkgs; [
          zig
          zls
        ]))
        ++ (lib.optionals cfg.toolchains.cpp.enable (with pkgs; [
          clang-tools
          gdb
        ]))
        ++ (lib.optionals cfg.toolchains.python.enable (with pkgs; [
          basedpyright
          ruff
        ]));

      # Clean runtimepath derivation staging lua/core, lua/languages, lua/ide, lua/plugins
      # without nvim/assets (R-05) and with Nix-native core.pack + core.theme + michi_theme shims.
      aikyaNvimRuntime = pkgs.runCommand "aikya-nvim-runtime" { } ''
        mkdir -p "$out/lua"
        cp -r "${cfg.src}/nvim/lua/core" "$out/lua/core"
        cp -r "${cfg.src}/nvim/lua/languages" "$out/lua/languages"
        cp -r "${cfg.src}/nvim/lua/ide" "$out/lua/ide"
        cp -r "${cfg.src}/nvim/lua/plugins" "$out/lua/plugins"
        chmod -R u+w "$out/lua"

        mv "$out/lua/core/theme.lua" "$out/lua/core/aikya_base46_theme.lua"
        cp "${./pack.lua}" "$out/lua/core/pack.lua"
        cp "${./theme.lua}" "$out/lua/core/theme.lua"
        cp "${./michi_theme.lua}" "$out/lua/michi_theme.lua"

        ${lib.optionalString (cfg.dashboard.panelAsset != null) ''
          mkdir -p "$out/assets"
          ln -s "${cfg.dashboard.panelAsset}" "$out/assets/dashboard-panel.png"
        ''}
      '';
    in
    {
      options.aikya = {
        enable = lib.mkOption {
          type = lib.types.bool;
          default = true;
          description = "Enable the Aikya NVF Neovim parity configuration.";
        };

        src = lib.mkOption {
          type = lib.types.path;
          default = ../..;
          description = "Source tree root providing nvim/lua modules.";
        };

        appName = lib.mkOption {
          type = lib.types.str;
          default = "aikya-nvim";
          description = "NVIM_APPNAME used by NVF isolation.";
        };

        base46Src = lib.mkOption {
          type = lib.types.nullOr lib.types.path;
          default = null;
          description = "Pinned AvengeMedia/base46 source path.";
        };

        theme.variant = lib.mkOption {
          type = lib.types.enum [ "dark" "light" ];
          default = "dark";
          description = "Default Rosé Pine / Base46 theme polarity.";
        };

        viAlias = lib.mkOption {
          type = lib.types.bool;
          default = false;
          description = "Expose `vi` wrapper alias for NVF.";
        };

        vimAlias = lib.mkOption {
          type = lib.types.bool;
          default = false;
          description = "Expose `vim` wrapper alias for NVF.";
        };

        dashboard.panelAsset = lib.mkOption {
          type = lib.types.nullOr lib.types.path;
          default = null;
          description = "Optional consumer-supplied dashboard panel image (never shipped from repo assets per R-05).";
        };

        toolchains = {
          rust.enable = lib.mkOption { type = lib.types.bool; default = true; description = "Bundle Rust IDE tools for NVF."; };
          zig.enable = lib.mkOption { type = lib.types.bool; default = true; description = "Bundle Zig IDE tools for NVF."; };
          go.enable = lib.mkOption { type = lib.types.bool; default = true; description = "Bundle Go IDE tools for NVF."; };
          cpp.enable = lib.mkOption { type = lib.types.bool; default = true; description = "Bundle C/C++ IDE tools for NVF."; };
          python.enable = lib.mkOption { type = lib.types.bool; default = true; description = "Bundle Python IDE tools for NVF."; };
        };
      };

      config = lib.mkIf cfg.enable {
        vim = {
          appname = cfg.appName;
          enableLuaLoader = true;
          viAlias = cfg.viAlias;
          vimAlias = cfg.vimAlias;

          additionalRuntimePaths = [ aikyaNvimRuntime ];
          extraPackages = baseExtraPackages ++ toolchainPackages;

          treesitter = {
            enable = true;
            fold = false;
            highlight.enable = true;
            indent.enable = true;
            grammars = treesitterGrammars;
          };

          startPlugins = [
            base46Plugin
            vp.rose-pine
            vp.plenary-nvim
            vp.nui-nvim
            vp.nvim-web-devicons
            vp.snacks-nvim
            vp.nvim-treesitter-textobjects
            vp.guihua-lua
            vp.neotest
            vp.nvim-dap
            vp.nvim-nio
          ];

          optPlugins = with vp; [
            lualine-nvim
            bufferline-nvim
            indent-blankline-nvim
            nvim-colorizer-lua
            which-key-nvim
            todo-comments-nvim
            trouble-nvim
            harpoon2
            oil-nvim
            flash-nvim
            vim-tmux-navigator
            persistence-nvim
            nvim-autopairs
            mini-surround
            mini-ai
            hardtime-nvim
            precognition-nvim
            blink-cmp
            friendly-snippets
            nvim-lspconfig
            conform-nvim
            nvim-lint
            gitsigns-nvim
            nvim-dap-ui
            nvim-dap-view
            nvim-dap-virtual-text
            nvim-dap-python
            FixCursorHold-nvim
            neotest-golang
            neotest-gtest
            neotest-python
            neotest-rust
            rustaceanvim
            go-nvim
            clangd_extensions-nvim
          ];

          luaConfigPre = ''
            vim.env.NVIM_SKIP_AUTO_INSTALL = "1"
            vim.env.NVIM_SKIP_MASON_INSTALL = "1"
            vim.g.aikya_nix = true
            vim.g.aikya_default_theme = ${lib.generators.toLua { } defaultTheme}
            vim.g.mapleader = " "
            vim.g.maplocalleader = " "
            vim.g.base46_cache = vim.fn.stdpath("data") .. "/base46/"

            vim.g.loaded_gzip = 1
            vim.g.loaded_fzf = 1
            vim.g.loaded_matchit = 1
            vim.g.loaded_matchparen = 1
            vim.g.loaded_netrw = 1
            vim.g.loaded_netrwPlugin = 1
            vim.g.loaded_remote_plugins = 1
            vim.g.loaded_spellfile_plugin = 1
            vim.g.loaded_tarPlugin = 1
            vim.g.loaded_tutor_mode_plugin = 1
            vim.g.loaded_2html_plugin = 1
            vim.g.loaded_zip = 1
            vim.g.loaded_zipPlugin = 1
            vim.g.loaded_nvim_dir_plugin = 1
            vim.g.loaded_nvim_net_plugin = 1
            vim.g.loaded_nvim_zip_plugin = 1
          '';

          luaConfigRC.aikyaInit = lib.nvim.dag.entryAfter [ "mappings" ] ''
            vim.g.mapleader = " "
            vim.g.maplocalleader = " "
            require("core.options")
            require("core.keymaps")
            require("core.autocmds")
            require("core.pack").setup(require("plugins"))
            require("core.theme").setup()
          '';
        };
      };
    };

  mkNeovim =
    {
      pkgs,
      nvf,
      src ? ../..,
      appName ? "aikya-nvim",
      base46Src ? null,
      themeVariant ? "dark",
      viAlias ? false,
      vimAlias ? false,
      panelAsset ? null,
      toolchains ? { },
      extraModules ? [ ],
    }:
    nvf.lib.neovimConfiguration {
      inherit pkgs;
      modules = [
        nvfModule
        {
          aikya = {
            enable = true;
            inherit src appName base46Src viAlias vimAlias;
            theme.variant = themeVariant;
            dashboard.panelAsset = panelAsset;
            toolchains = {
              rust.enable = toolchains.rust or true;
              zig.enable = toolchains.zig or true;
              go.enable = toolchains.go or true;
              cpp.enable = toolchains.cpp or true;
              python.enable = toolchains.python or true;
            };
          };
        }
      ] ++ extraModules;
    };
in
{
  inherit nvfModule mkNeovim;
}

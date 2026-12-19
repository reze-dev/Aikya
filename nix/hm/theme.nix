{ config, lib, pkgs, ... }:
let
  cfg = config.programs.aikya;
  tcfg = cfg.theme;
  src = cfg.src;

  isLight = tcfg.variant == "light";
  base46Theme = if isLight then "rosepine-dawn" else "rosepine";
  kittyThemeFile = if isLight then "rosepine-light.conf" else "rosepine-dark.conf";

  # Generate byte-identical Rosé Pine static theme files directly from theme-gen
  # without duplicating hex palettes in Nix.
  staticGeneratedThemes = pkgs.runCommand "aikya-static-themes-${tcfg.variant}" { } ''
    mkdir -p "$out" "$TMPDIR/home" "$TMPDIR/cache"
    HOME="$TMPDIR/home" XDG_CACHE_HOME="$TMPDIR/cache" \
      bash "${src}/tmux/scripts/theme-gen" "${tcfg.variant}"
    cp -r "$TMPDIR/cache/aikya/theme/." "$out/"
  '';

  batEffective = cfg.theme.bat.enable;
  btopEffective = cfg.theme.btop.enable || cfg.platform.btop.enable;
in
{
  config = lib.mkIf cfg.enable {
    xdg.configFile = lib.mkMerge [
      # Immutable theme definitions (always safe to symlink cleanly)
      (lib.mkIf cfg.workspace.tmux.enable {
        "tmux/themes/palette.conf".source = "${src}/tmux/themes/palette.conf";
        "tmux/themes/dark.conf".source = "${src}/tmux/themes/dark.conf";
        "tmux/themes/light.conf".source = "${src}/tmux/themes/light.conf";
      })

      (lib.mkIf cfg.terminal.kitty.enable {
        "kitty/rosepine-dark.conf".source = "${src}/kitty/rosepine-dark.conf";
        "kitty/rosepine-light.conf".source = "${src}/kitty/rosepine-light.conf";
      })

      (lib.mkIf batEffective {
        "bat/config".source = "${src}/bat/config";
        "bat/themes/tmux-dark.tmTheme".source = "${src}/bat/themes/tmux-dark.tmTheme";
        "bat/themes/tmux-light.tmTheme".source = "${src}/bat/themes/tmux-light.tmTheme";
      })

      (lib.mkIf cfg.theme.glow.enable {
        "glow/glow.yml".source = "${src}/glow/glow.yml";
      })

      (lib.mkIf cfg.theme.starship.enable {
        "starship.toml".source = "${staticGeneratedThemes}/starship.toml";
      })

      (lib.mkIf cfg.shell.fish.enable {
        "fish/conf.d/aikya-theme.fish".source = "${src}/fish/conf.d/aikya-theme.fish";
      })

      # Static active theme mode (theme.switch.enable == false):
      # Nix owns the active theme links deterministically matching theme.variant.
      (lib.mkIf (!tcfg.switch.enable && cfg.workspace.tmux.enable) {
        "tmux/themes/active.theme".text =
          "# Managed declaratively by AIKYA Home Manager\nsource-file -q ~/.config/tmux/themes/${tcfg.variant}.conf\n";
      })

      (lib.mkIf (!tcfg.switch.enable && cfg.terminal.kitty.enable) {
        "kitty/active-theme.conf".source = "${src}/kitty/${kittyThemeFile}";
      })

      (lib.mkIf (!tcfg.switch.enable && cfg.discovery.television.enable) {
        "television/themes/aikya-active.toml".source = "${staticGeneratedThemes}/television-theme.toml";
      })

      (lib.mkIf (!tcfg.switch.enable && cfg.files.superfile.enable) {
        "superfile/theme/aikya-active.toml".source = "${staticGeneratedThemes}/superfile-theme.toml";
      })

      (lib.mkIf (!tcfg.switch.enable && btopEffective) {
        "btop/themes/aikya-active.theme".source = "${staticGeneratedThemes}/btop.theme";
      })

      (lib.mkIf (!tcfg.switch.enable && cfg.platform.k9s.enable) {
        "k9s/skins/aikya-active.yaml".source = "${staticGeneratedThemes}/k9s-skin.yaml";
        "k9s/config.yaml".text = ''
          k9s:
            ui:
              skin: aikya-active
        '';
      })
    ];

    # When theme.switch.enable = false, propagate initial static polarity cleanly via env/state
    # without touching Nix store at runtime; when switch.enable = true, seed writable non-symlink
    # files only when missing so runtime `theme-switch` / `aikya theme set` remain functional (D-06/D-07).
    xdg.stateFile = lib.mkIf (!tcfg.switch.enable) (lib.mkMerge [
      {
        "aikya/theme-variant".text = "${tcfg.variant}\n";
      }
      (lib.mkIf cfg.editor.enable {
        "nvim/base46-theme".text = "${base46Theme}\n";
        "${cfg.editor.appName}/base46-theme".text = "${base46Theme}\n";
      })
    ]);

    home.activation.aikyaThemeSeed = lib.mkIf tcfg.switch.enable (
      lib.hm.dag.entryAfter [ "linkGeneration" ] ''
        _state_home="''${XDG_STATE_HOME:-$HOME/.local/state}"
        _cache_home="''${XDG_CACHE_HOME:-$HOME/.cache}"
        _cfg_home="''${XDG_CONFIG_HOME:-$HOME/.config}"

        mkdir -p "$_state_home/aikya" "$_state_home/nvim" "$_state_home/${cfg.editor.appName}"

        if [ ! -e "$_state_home/aikya/theme-variant" ] && [ ! -L "$_state_home/aikya/theme-variant" ]; then
          printf '%s\n' "${tcfg.variant}" > "$_state_home/aikya/theme-variant"
        fi
        if [ ! -e "$_state_home/nvim/base46-theme" ] && [ ! -L "$_state_home/nvim/base46-theme" ]; then
          printf '%s\n' "${base46Theme}" > "$_state_home/nvim/base46-theme"
        fi
        if [ ! -e "$_state_home/${cfg.editor.appName}/base46-theme" ] && [ ! -L "$_state_home/${cfg.editor.appName}/base46-theme" ]; then
          printf '%s\n' "${base46Theme}" > "$_state_home/${cfg.editor.appName}/base46-theme"
        fi

        _seed_variant="${tcfg.variant}"
        if [ -r "$_state_home/aikya/theme-variant" ] && [ ! -L "$_state_home/aikya/theme-variant" ]; then
          _v="$(tr -d '[:space:]' < "$_state_home/aikya/theme-variant")"
          if [ "$_v" = "dark" ] || [ "$_v" = "light" ]; then
            _seed_variant="$_v"
          fi
        fi

        if [ ! -e "$_cache_home/aikya/theme/palette.env" ] && [ -x "${cfg.package}/share/aikya/tmux/scripts/theme-gen" ]; then
          XDG_CACHE_HOME="$_cache_home" bash "${cfg.package}/share/aikya/tmux/scripts/theme-gen" "$_seed_variant" >/dev/null 2>&1 || true
        fi

        _seed_regular() {
          _src="$1"
          _dst="$2"
          if [ -r "$_src" ] && [ ! -e "$_dst" ] && [ ! -L "$_dst" ]; then
            mkdir -p -- "$(dirname -- "$_dst")"
            cp -- "$_src" "$_dst"
            chmod 0644 "$_dst"
          fi
        }

        ${lib.optionalString cfg.workspace.tmux.enable ''
          if [ ! -e "$_cfg_home/tmux/themes/active.theme" ] && [ ! -L "$_cfg_home/tmux/themes/active.theme" ]; then
            mkdir -p "$_cfg_home/tmux/themes"
            printf 'source-file -q ~/.config/tmux/themes/%s.conf\n' "$_seed_variant" > "$_cfg_home/tmux/themes/active.theme"
          fi
        ''}

        ${lib.optionalString cfg.terminal.kitty.enable ''
          _kitty_src="${src}/kitty/rosepine-$_seed_variant.conf"
          _seed_regular "$_kitty_src" "$_cfg_home/kitty/active-theme.conf"
        ''}

        ${lib.optionalString cfg.discovery.television.enable ''
          _seed_regular "$_cache_home/aikya/theme/television-theme.toml" "$_cfg_home/television/themes/aikya-active.toml"
        ''}

        ${lib.optionalString cfg.files.superfile.enable ''
          _seed_regular "$_cache_home/aikya/theme/superfile-theme.toml" "$_cfg_home/superfile/theme/aikya-active.toml"
        ''}

        ${lib.optionalString btopEffective ''
          _seed_regular "$_cache_home/aikya/theme/btop.theme" "$_cfg_home/btop/themes/aikya-active.theme"
        ''}

        ${lib.optionalString cfg.platform.k9s.enable ''
          _seed_regular "$_cache_home/aikya/theme/k9s-skin.yaml" "$_cfg_home/k9s/skins/aikya-active.yaml"
          if [ ! -e "$_cfg_home/k9s/config.yaml" ] && [ ! -L "$_cfg_home/k9s/config.yaml" ]; then
            mkdir -p "$_cfg_home/k9s"
            printf '# aikya-managed: theme-switch\nk9s:\n  ui:\n    skin: aikya-active\n' > "$_cfg_home/k9s/config.yaml"
          fi
        ''}
      ''
    );
  };
}

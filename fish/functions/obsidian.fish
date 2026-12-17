function obsidian --description 'Launch Flatpak Obsidian (md.obsidian.Obsidian)'
    if not command -q flatpak
        echo 'obsidian: flatpak is not installed (requires Flatpak md.obsidian.Obsidian)' >&2
        return 127
    end
    if not command flatpak info md.obsidian.Obsidian >/dev/null 2>&1
        echo 'obsidian: Flatpak app md.obsidian.Obsidian is not installed' >&2
        return 127
    end
    command flatpak run md.obsidian.Obsidian $argv
end

--[[
  ╔══════════════════════════════════════════════════════════════╗
  ║                    Neovim Configuration                      ║
  ║                     by reze · 2026                           ║
  ╚══════════════════════════════════════════════════════════════╝
--]]

vim.g.mapleader = " "
vim.g.maplocalleader = " "

vim.loader.enable()

-- Disable unused builtin plugins early before runtime sourcing.
vim.g.loaded_gzip = 1
-- Snacks owns editor picking. Skip the Vim integration shipped by some fzf packages.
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

require("core.options")
require("core.keymaps")
require("core.autocmds")

require("core.pack").setup(require("plugins"))
require("core.theme").setup()

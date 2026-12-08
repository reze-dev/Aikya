-- Preserve inherited toolchain precedence and add optional fallbacks once.
local home = vim.env.HOME or vim.fn.expand("~")
local data_dir = vim.fn.stdpath("data")
local raw_path = vim.env.PATH or ""
local path = vim.split(raw_path, ":", { plain = true, trimempty = true })
local seen = {}
for i = 1, #path do
  seen[path[i]] = true
end
for _, dir in ipairs({
  home .. "/go/bin",
  home .. "/.cargo/bin",
  home .. "/.local/bin",
  data_dir .. "/mason/bin",
}) do
  if not seen[dir] and vim.uv.fs_stat(dir) then
    seen[dir] = true
    path[#path + 1] = dir
  end
end
vim.env.PATH = table.concat(path, ":")

-- ─── Editor Options ───────────────────────────────────────────
local opt = vim.opt

-- Line numbers
opt.number = true
opt.relativenumber = true
opt.signcolumn = "yes"
opt.cursorline = true

-- Tabs & indentation (treesitter + filetype indent own this; smartindent fights them)
opt.tabstop = 2
opt.shiftwidth = 2
opt.softtabstop = 2
opt.expandtab = true
opt.smartindent = false
opt.autoindent = true
opt.breakindent = true
opt.shiftround = true

-- Search
opt.ignorecase = true
opt.smartcase = true
opt.hlsearch = true
opt.incsearch = true

-- Appearance
opt.termguicolors = true
opt.background = "dark"
opt.showmode = false -- lualine handles this
opt.pumheight = 10
opt.pumblend = 0
opt.winblend = 0
opt.winborder = "rounded" -- Neovim 0.11+: default border for all floats
opt.conceallevel = 0
opt.cmdheight = 1
opt.laststatus = 3 -- global statusline
opt.list = true
opt.listchars = { tab = "» ", trail = "·", nbsp = "␣" }
opt.fillchars = { eob = " ", fold = " ", foldopen = "v", foldsep = " ", foldclose = ">" }
opt.shortmess:append("sI") -- disable nvim intro

-- Behavior
opt.mouse = "a"
opt.wrap = false
opt.linebreak = true -- only takes effect when wrap is on (see WrapSpell autocmd)
opt.scrolloff = 8
opt.sidescrolloff = 8
opt.splitright = true
opt.splitbelow = true
opt.swapfile = false
opt.backup = false
opt.undofile = true
local undo_dir = data_dir .. "/undo"
opt.undodir = undo_dir
if not vim.uv.fs_stat(undo_dir) then
  vim.fn.mkdir(undo_dir, "p")
end
opt.updatetime = 200
opt.autoread = true
opt.timeoutlen = 300
opt.completeopt = { "menu", "menuone", "noselect" }
opt.confirm = true
opt.inccommand = "split"
opt.jumpoptions = "view"
opt.smoothscroll = true
opt.grepprg = "rg --vimgrep"
opt.grepformat = "%f:%l:%c:%m"
opt.diffopt:append("linematch:60")
opt.sessionoptions:append("globals")

-- Folding: starts manual; treesitter/LSP plugins enable expr folding per buffer.
opt.foldmethod = "manual"
opt.foldlevelstart = 99

-- Defer clipboard provider discovery off the critical startup path.
vim.schedule(function()
  vim.opt.clipboard = "unnamedplus"
end)

-- Disable unused builtin providers
vim.g.loaded_python3_provider = 0
vim.g.loaded_ruby_provider = 0
vim.g.loaded_perl_provider = 0
vim.g.loaded_node_provider = 0

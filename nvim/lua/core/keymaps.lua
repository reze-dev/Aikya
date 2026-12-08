-- ─── Global Keymaps ───────────────────────────────────────────
-- Plugin-specific keymaps live in their respective plugin files.
local function map(mode, lhs, rhs, opts)
  opts = opts or {}
  if opts.silent == nil then
    opts.silent = true
  end
  vim.keymap.set(mode, lhs, rhs, opts)
end

-- Better escape
map("i", "jk", function()
  return vim.bo.buftype == "prompt" and "jk" or "<Esc>"
end, { expr = true, desc = "Exit insert mode in editor buffers" })

map("n", "<leader>w", "<cmd>w<cr>", { desc = "Save file" })
map("n", "<leader>qq", "<cmd>q<cr>", { desc = "Quit window" })
map("n", "<leader>Q", "<cmd>confirm qa<cr>", { desc = "Quit all (confirm)" })

vim.api.nvim_create_user_command("Build", function(ev) require("core.build").run(ev.fargs) end, {
  desc = "Build current project or run a language-specific build task",
  nargs = "*",
  complete = function(...) return require("core.build").complete(...) end,
})
vim.api.nvim_create_user_command("BuildStop", function() require("core.build").stop() end,
  { desc = "Stop the current project's build" })
vim.api.nvim_create_user_command("Task", function(ev) require("core.build").task(ev.args) end, {
  nargs = 1,
  desc = "Run a named project task",
  complete = function(arg_lead) return require("core.build").complete_tasks(arg_lead) end,
})
vim.api.nvim_create_user_command("Tasks", function() require("core.build").pick_task() end,
  { desc = "Select and run a project task from .nvim-tasks.json" })
vim.api.nvim_create_user_command("Run", function(ev) require("core.run").run(ev.fargs) end, {
  desc = "Run the current program (or -m module for Python)",
  nargs = "*",
  complete = function(...) return require("core.run").complete(...) end,
})
vim.api.nvim_create_user_command("PythonRepl", function() require("languages.python").repl() end,
  { desc = "Toggle the project Python REPL" })

map("n", "<leader>cb", "<cmd>Build<cr>", { desc = "Build project" })
map("n", "<leader>cB", "<cmd>BuildStop<cr>", { desc = "Stop build" })
map("n", "<leader>cR", "<cmd>Run<cr>", { desc = "Run program" })
map("n", "<leader>ck", "<cmd>Tasks<cr>", { desc = "Pick project task" })

-- Clear search highlights (also <Esc> in normal mode)
map("n", "<leader>nh", "<cmd>nohlsearch<cr>", { desc = "Clear search highlights" })
map("n", "<Esc>", "<cmd>nohlsearch<cr>", { desc = "Clear search highlights" })

-- Resize windows with arrows (Ctrl-h/j/k/l handled by vim-tmux-navigator)
map("n", "<C-Up>", "<cmd>resize +2<cr>", { desc = "Increase window height" })
map("n", "<C-Down>", "<cmd>resize -2<cr>", { desc = "Decrease window height" })
map("n", "<C-Left>", "<cmd>vertical resize -2<cr>", { desc = "Decrease window width" })
map("n", "<C-Right>", "<cmd>vertical resize +2<cr>", { desc = "Increase window width" })

-- Window splits
map("n", "<leader>|", "<cmd>vsplit<cr>", { desc = "Vertical split" })
map("n", "<leader>-", "<cmd>split<cr>", { desc = "Horizontal split" })
map("n", "<leader>qw", "<cmd>close<cr>", { desc = "Close window" })

-- Buffer navigation (<S-h>/<S-l> shadow H/L top/bottom — intentional)
map("n", "<S-h>", "<cmd>bprevious<cr>", { desc = "Previous buffer" })
map("n", "<S-l>", "<cmd>bnext<cr>", { desc = "Next buffer" })
map("n", "<leader>bd", function() Snacks.bufdelete() end, { desc = "Close buffer, keep split" })
map("n", "<leader>bD", function() Snacks.bufdelete({ force = true }) end, { desc = "Force close buffer, keep split" })

-- Move lines up/down in visual mode
map("x", "J", ":<C-u>m '>+1<cr>gv=gv", { desc = "Move selection down" })
map("x", "K", ":<C-u>m '<-2<cr>gv=gv", { desc = "Move selection up" })

-- Stay in visual mode when indenting
map("x", "<", "<gv", { desc = "Indent left" })
map("x", ">", ">gv", { desc = "Indent right" })

-- Keep cursor centered when scrolling & searching
map("n", "<C-d>", "<C-d>zz", { desc = "Scroll down (centered)" })
map("n", "<C-u>", "<C-u>zz", { desc = "Scroll up (centered)" })
map("n", "n", "nzzzv", { desc = "Next search result (centered)" })
map("n", "N", "Nzzzv", { desc = "Previous search result (centered)" })

-- Join lines without moving cursor
map("n", "J", function()
  local cursor = vim.api.nvim_win_get_cursor(0)
  vim.cmd.normal({ args = { vim.v.count1 .. "J" }, bang = true })
  vim.api.nvim_win_set_cursor(0, cursor)
end, { desc = "Join lines" })

-- Paste/delete without overwriting register (visual only; <leader>d = DAP, <leader>p = Projects in Normal)
map("x", "<leader>p", "P", { desc = "Paste without overwriting register" })
map("x", "<leader>d", [["_d]], { desc = "Delete without yanking" })

-- UI toggles
map("n", "<leader>uw", "<cmd>TrimToggle<cr>", { desc = "Toggle trim whitespace on save" })

-- Leave Terminal mode cleanly
map("t", "<Esc><Esc>", "<C-\\><C-n>", { desc = "Exit terminal mode" })

-- Quickfix navigation (pcall: empty list otherwise errors E42/E553)
local function jump_quickfix(command)
  if pcall(vim.cmd, { cmd = command, count = vim.v.count1 }) then
    vim.cmd("normal! zz")
  end
end
map("n", "]q", function() jump_quickfix("cnext") end, { desc = "Next quickfix item" })
map("n", "[q", function() jump_quickfix("cprev") end, { desc = "Previous quickfix item" })

-- Select all (kept off <C-a> to preserve increment)
map("n", "<leader><C-a>", "ggVG", { desc = "Select all" })

-- Built-in vim.pack plugin manager
map("n", "<leader>L", "<cmd>PackStatus<cr>", { desc = "Show vim.pack plugin status" })

-- Neovim 0.13 built-in optional packages (lazy-loaded on first invocation, 0 ms startup cost)
local function lazy_packadd_cmd(cmd_name, pack_name, nargs)
  local opts = {
    nargs = nargs or "*",
    bang = true,
    desc = "Lazy-load built-in " .. pack_name,
  }
  if opts.nargs ~= 0 then
    opts.complete = "file"
  end
  vim.api.nvim_create_user_command(cmd_name, function(ev)
    pcall(vim.api.nvim_del_user_command, cmd_name)
    vim.cmd.packadd(pack_name)
    vim.cmd({
      cmd = cmd_name,
      args = #ev.fargs > 0 and ev.fargs or nil,
      bang = ev.bang,
      mods = ev.smods,
      range = ev.range > 0 and { ev.line1, ev.line2 } or nil,
      count = ev.count ~= -1 and ev.count or nil,
    })
  end, opts)
end

lazy_packadd_cmd("Undotree", "nvim.undotree", 0)
lazy_packadd_cmd("DiffTool", "nvim.difftool", "*")
lazy_packadd_cmd("Cfilter", "cfilter", "+")
lazy_packadd_cmd("Lfilter", "cfilter", "+")
map("n", "<leader>uu", "<cmd>Undotree<cr>", { desc = "Toggle built-in Undotree" })

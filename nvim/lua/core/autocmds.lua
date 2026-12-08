-- ─── Autocommands ─────────────────────────────────────────────
local augroup = vim.api.nvim_create_augroup
local autocmd = vim.api.nvim_create_autocmd

-- Highlight on yank
autocmd("TextYankPost", {
  group = augroup("YankHighlight", { clear = true }),
  callback = function()
    vim.hl.hl_op({ higroup = "IncSearch", timeout = 200 })
  end,
})

-- Resize splits when window is resized
autocmd("VimResized", {
  group = augroup("ResizeSplits", { clear = true }),
  callback = function()
    local current_tab = vim.fn.tabpagenr()
    vim.cmd("tabdo wincmd =")
    vim.cmd("tabnext " .. current_tab)
  end,
})

-- Go to last cursor position when opening a file
autocmd("BufReadPost", {
  group = augroup("LastPosition", { clear = true }),
  callback = function(event)
    local exclude = { "gitcommit", "gitrebase", "hgcommit" }
    local buf = event.buf
    if not vim.api.nvim_buf_is_valid(buf) or vim.bo[buf].buftype ~= "" then
      return
    end
    if vim.tbl_contains(exclude, vim.bo[buf].filetype) or vim.b[buf].last_loc then
      return
    end
    vim.b[buf].last_loc = true
    local mark = vim.api.nvim_buf_get_mark(buf, '"')
    local lcount = vim.api.nvim_buf_line_count(buf)
    if mark[1] > 0 and mark[1] <= lcount then
      pcall(vim.api.nvim_win_set_cursor, 0, mark)
      pcall(vim.cmd, "normal! zv")
    end
  end,
})

-- Close utility filetypes with q
autocmd("FileType", {
  group = augroup("CloseWithQ", { clear = true }),
  pattern = {
    "PlenaryTestPopup",
    "checkhealth",
    "dap-repl",
    "dap-view",
    "dap-view-term",
    "dbout",
    "gitsigns.blame",
    "grug-far",
    "help",
    "lspinfo",
    "man",
    "nvim-undotree",
    "neotest-attach",
    "neotest-output",
    "neotest-output-panel",
    "neotest-summary",
    "qf",
    "snacks_notif_history",
    "snacks_win",
    "spectre_panel",
    "startuptime",
  },
  callback = function(event)
    vim.bo[event.buf].buflisted = false
    vim.keymap.set("n", "q", function()
      pcall(vim.cmd, "close")
    end, { buf = event.buf, silent = true, nowait = true, desc = "Close window" })
  end,
})

-- Auto create directories when saving a file
autocmd("BufWritePre", {
  group = augroup("AutoCreateDir", { clear = true }),
  callback = function(event)
    if event.match:match("^%w%w+:[\\/][\\/]") then
      return
    end
    local file = vim.uv.fs_realpath(event.match) or event.match
    local dir = vim.fn.fnamemodify(file, ":p:h")
    if not vim.uv.fs_stat(dir) then
      vim.fn.mkdir(dir, "p")
    end
  end,
})

-- Remove trailing whitespace on save (opt-out via :TrimToggle, skips markdown)
vim.g.trim_whitespace = vim.g.trim_whitespace == nil and true or vim.g.trim_whitespace
vim.api.nvim_create_user_command("TrimToggle", function()
  vim.g.trim_whitespace = not vim.g.trim_whitespace
  vim.notify("Trim whitespace on save " .. (vim.g.trim_whitespace and "enabled" or "disabled"), vim.log.levels.INFO)
end, { desc = "Toggle trailing-whitespace trimming on save" })

autocmd("BufWritePre", {
  group = augroup("TrimWhitespace", { clear = true }),
  pattern = "*",
  callback = function(event)
    local buf = vim.bo[event.buf]
    if not vim.g.trim_whitespace or buf.binary or not buf.modifiable then
      return
    end
    local ft = buf.filetype
    if ft == "markdown" or ft == "markdown.mdx" or ft == "gitcommit" or ft == "diff" or ft == "patch" then
      return
    end
    local editorconfig = vim.b[event.buf].editorconfig
    if type(editorconfig) == "table" and editorconfig.trim_trailing_whitespace ~= nil then
      return
    end
    if not require("core.format").autoformat_enabled(event.buf) then
      return
    end
    vim.api.nvim_buf_call(event.buf, function()
      local view = vim.fn.winsaveview()
      vim.cmd([[silent keepjumps keeppatterns %s/\s\+$//e]])
      vim.fn.winrestview(view)
    end)
  end,
})

-- Wrap and spell check in text filetypes
autocmd("FileType", {
  group = augroup("WrapSpell", { clear = true }),
  pattern = { "text", "plaintex", "typst", "gitcommit", "markdown" },
  callback = function(event)
    if vim.b[event.buf].bigfile then
      return
    end
    vim.opt_local.wrap = true
    vim.opt_local.spell = true
  end,
})

-- Register infrastructure filetype rules before the first buffer filetype detection
autocmd({ "BufReadPre", "BufNewFile" }, {
  group = augroup("InfrastructureFiletypes", { clear = true }),
  once = true,
  callback = function()
    require("languages.infrastructure").filetypes()
  end,
})

-- Don't auto-continue comments with o/O or Enter
autocmd("FileType", {
  group = augroup("NoAutoComment", { clear = true }),
  pattern = { "*" },
  callback = function()
    vim.opt_local.formatoptions:remove({ "c", "r", "o" })
  end,
})

-- Start typing in foreground job terminals. Snacks controls its own entry mode.
autocmd("TermOpen", {
  group = augroup("InteractiveTerminal", { clear = true }),
  callback = function(event)
    if vim.fn.win_gettype() == "autocmd" or vim.b[event.buf].snacks_terminal then return end
    local channel = vim.api.nvim_get_chan_info(vim.bo[event.buf].channel)
    if channel.stream == "job" and channel.mode == "terminal" then
      vim.cmd.startinsert()
    end
  end,
})

-- Big files (> 1 MiB): disable heavy features cleanly
autocmd("BufReadPre", {
  group = augroup("BigFile", { clear = true }),
  callback = function(event)
    local state, options = vim.b[event.buf], vim.bo[event.buf]
    local stat = vim.uv.fs_stat(event.match)
    if stat and stat.size > 1024 * 1024 then
      state.bigfile_restore = state.bigfile_restore or {
        undofile = options.undofile,
        swapfile = options.swapfile,
        ibl_disable = state.ibl_disable,
      }
      state.bigfile = true
      state.ibl_disable = true
      options.swapfile = false
      options.undofile = false
      vim.opt_local.foldmethod = "manual"
      vim.opt_local.foldexpr = "0"
      vim.opt_local.spell = false
    elseif state.bigfile_restore then
      local restore = state.bigfile_restore
      state.bigfile, state.bigfile_restore = nil, nil
      state.ibl_disable = restore.ibl_disable
      options.swapfile, options.undofile = restore.swapfile, restore.undofile
      if options.syntax == "OFF" then
        options.syntax = options.filetype
      end
    end
  end,
})

autocmd({ "BufReadPost", "BufWinEnter" }, {
  group = augroup("BigFileSyntax", { clear = true }),
  callback = function(event)
    if vim.b[event.buf].bigfile then
      vim.bo[event.buf].syntax = "OFF"
      if event.event == "BufWinEnter" then
        vim.opt_local.spell = false
      end
    end
  end,
})

-- Fix conceallevel for json files
autocmd("FileType", {
  group = augroup("JsonConceal", { clear = true }),
  pattern = { "json", "jsonc", "json5" },
  callback = function()
    vim.opt_local.conceallevel = 0
  end,
})

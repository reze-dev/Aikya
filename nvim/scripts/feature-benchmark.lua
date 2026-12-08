local function measure_completion_ranking()
  require("core.pack").load({ "blink.cmp" })
  assert(vim.wait(10000, function()
    return package.loaded["blink.cmp.keymap.apply"] ~= nil
  end, 1), "Blink did not finish matcher setup")
  local fuzzy = require("blink.cmp.fuzzy")
  local config = require("blink.cmp.config")
  config.fuzzy.frecency.path = vim.fn.tempname()
  local verbs = { "resolve", "render", "read", "register", "refresh", "remove", "release", "report" }
  local nouns = { "Workspace", "Window", "Worker", "Widget", "Warning", "Watcher", "Wrapper", "Writer" }
  local providers = { lsp = {}, buffer = {} }
  for _, verb in ipairs(verbs) do
    for _, noun in ipairs(nouns) do
      for _, detail in ipairs({ "Config", "Context", "Cache", "Client", "Entry", "Index", "State", "Status" }) do
        local label = verb .. noun .. detail
        table.insert(providers.lsp, { label = label, kind = 3, source_id = "lsp" })
        table.insert(providers.buffer, { label = label:lower(), kind = 1, source_id = "buffer" })
      end
    end
  end
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {
    "local workspace = resolveWorkspaceConfig()",
    "local watcher = registerWatcherClient(workspace)",
  })
  local range = config.completion.keyword.range
  local queries = { "resolveWork", "regWat", "readWin", "renderWid", "refreshWr", "releaseWo", "removeWar", "reportWri" }
  local first = fuzzy.fuzzy(queries[1], #queries[1], providers, range)
  assert(first[1] and first[1].label:match("^resolveWork"), "Blink did not rank the expected prefix first")

  local count = #queries * 25
  local start = vim.uv.hrtime()
  for i = 1, count do
    local query = queries[(i - 1) % #queries + 1]
    local matches = fuzzy.fuzzy(query, #query, providers, range)
    assert(#matches > 0, "Blink returned no matches for " .. query)
  end
  local elapsed = (vim.uv.hrtime() - start) / 1e6 / count
  io.stdout:write(("IDE_BLINK_BACKEND=%s\nIDE_FEATURE_MS=%.4f\n"):format(fuzzy.implementation_type, elapsed))
end

local function measure()
  local feature = vim.env.NVIM_BENCH_FEATURE
  if feature == "completion-ranking" then
    return measure_completion_ranking()
  end
  local start = vim.uv.hrtime()
  local count = 1
  local finished

  if feature == "oil" then
    vim.cmd.Oil()
    assert(vim.wait(10000, function()
      return vim.bo.filetype == "oil" and require("oil").get_entry_on_line(0, 1) ~= nil
    end, 1), "Oil did not display an entry")
  elseif feature == "picker" then
    local picker = Snacks.picker.files({ cwd = vim.fn.getcwd() })
    assert(vim.wait(10000, function() return picker:count() > 0 end, 1), "Picker found no files")
    finished = vim.uv.hrtime()
    assert(vim.wait(10000, function() return not picker:is_active() end, 1), "Picker did not finish")
    picker:close()
  elseif feature == "lsp" then
    assert(vim.wait(10000, function()
      return #vim.lsp.get_clients({ bufnr = 0, name = "gopls" }) == 1
    end, 1), "gopls did not attach")
  elseif feature == "debug-ui" then
    vim.cmd.DapViewOpen()
    assert(vim.wait(10000, function()
      return vim.iter(vim.api.nvim_list_wins()):any(function(win)
        return vim.bo[vim.api.nvim_win_get_buf(win)].filetype == "dap-view"
      end)
    end, 1), "DAP View did not open")
  elseif feature == "statusline" then
    require("core.pack").load({ "lualine.nvim" })
    local opts = { winid = vim.api.nvim_get_current_win() }
    local statusline
    local filename = vim.fn.expand("%:t")
    assert(vim.wait(2500, function()
      statusline = vim.o.statusline
      if not statusline:find("lualine", 1, true) then return false end
      local rendered = vim.api.nvim_eval_statusline(statusline, opts)
      return rendered.str:find(filename, 1, true) ~= nil
    end, 10), "Statusline did not render the filename")
    count = 500
    start = vim.uv.hrtime()
    for i = 1, count do
      vim.api.nvim_win_set_cursor(0, { 1 + i % math.min(5, vim.api.nvim_buf_line_count(0)), 0 })
      vim.api.nvim_eval_statusline(statusline, opts)
    end
  elseif feature == "harpoon" then
    local root = vim.fn.tempname()
    vim.fn.mkdir(root, "p")
    vim.fn.writefile({ "module example.com/harpoon" }, root .. "/go.mod")
    require("core.pack").load({ "harpoon", "lualine.nvim" })
    local harpoon = require("core.harpoon")
    local buffers = {}
    for index, name in ipairs({ "first.txt", "second.txt" }) do
      local file = vim.fs.joinpath(root, name)
      vim.fn.writefile({ name }, file)
      vim.cmd.edit(vim.fn.fnameescape(file))
      harpoon.list():add()
      buffers[index] = vim.api.nvim_get_current_buf()
    end
    local first = assert(vim.fn.maparg(vim.g.mapleader .. "h1", "n", false, true).callback)
    local second = assert(vim.fn.maparg(vim.g.mapleader .. "h2", "n", false, true).callback)
    first()
    assert(vim.api.nvim_get_current_buf() == buffers[1] and harpoon.index() == 1)
    second()
    assert(vim.api.nvim_get_current_buf() == buffers[2] and harpoon.index() == 2)
    count = 100
    start = vim.uv.hrtime()
    for _ = 1, count / 2 do
      first()
      second()
    end
  else
    error("Unrecognized benchmark feature: " .. tostring(feature))
  end

  io.stdout:write(("IDE_FEATURE_MS=%.4f\n"):format(((finished or vim.uv.hrtime()) - start) / 1e6 / count))
end

if vim.env.NVIM_BENCH_FEATURE == "completion" then
  if package.loaded["blink.cmp"] then
    io.stderr:write("Use an empty buffer to measure Blink's first-use setup\n")
    vim.cmd("cquit 1")
  end
  vim.defer_fn(function()
    local started = vim.uv.hrtime()
    vim.api.nvim_input("i")
    local function poll()
      local elapsed = (vim.uv.hrtime() - started) / 1e6
      if vim.api.nvim_get_mode().mode == "i" and vim.fn.maparg("<C-y>", "i") ~= "" then
        io.stdout:write(("IDE_FEATURE_MS=%.4f\n"):format(elapsed))
        vim.cmd("qa!")
      elseif elapsed >= 10000 then
        io.stderr:write("Blink did not install Insert-mode mappings\n")
        vim.cmd("cquit 1")
      else
        vim.defer_fn(poll, 1)
      end
    end
    vim.defer_fn(poll, 1)
  end, 0)
else
  local ok, err = xpcall(measure, debug.traceback)
  if not ok then
    io.stderr:write(err .. "\n")
    vim.cmd("cquit 1")
  end
end

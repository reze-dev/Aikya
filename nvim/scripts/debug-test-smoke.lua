local ok, err = xpcall(function()
  local dap = require("dap")
  local buf = vim.api.nvim_get_current_buf()
  if vim.bo.filetype == "go" then vim.cmd("GoBuildTags debug_fixture") end
  if vim.bo.filetype == "rust" then
    local params = { textDocument = { uri = vim.uri.from_buf(buf) } }
    assert(vim.wait(15000, function()
      local client = vim.lsp.get_clients({ bufnr = buf, name = "rust-analyzer" })[1]
      if not client then return false end
      local result = client:request_sync("experimental/runnables", params, 1000, buf)
      return result and type(result.result) == "table" and vim.iter(result.result):any(function(runnable)
        return runnable.label:find("fixture", 1, true) ~= nil
      end)
    end, 200), "rust-analyzer has not indexed the debug test")
  end
  vim.api.nvim_win_set_cursor(0, { 7, 0 })
  dap.toggle_breakpoint()
  require("neotest").run.run({ strategy = "dap" })
  assert(vim.wait(15000, function()
    local session = dap.session()
    return session and session.current_frame and session.current_frame.line == 7
  end), "Debugger did not stop inside the nearest test")
  dap.terminate()
  assert(vim.wait(5000, function() return not dap.session() end), "Test debug session did not terminate")
  print("Nearest " .. vim.bo[buf].filetype .. " test hit the breakpoint through Neotest")
end, debug.traceback)
if not ok then
  io.stderr:write(err .. "\n" .. vim.fn.execute("messages") .. "\n")
  vim.cmd("cquit 1")
end
vim.cmd("qa!")

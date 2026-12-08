local ok, err = xpcall(function()
  require("core.pack").load({ "nvim-dap", "lualine.nvim" })
  local dap = require("dap")
  local ft = vim.bo.filetype
  local file = vim.api.nvim_buf_get_name(0)
  local cases = {
    python = { "python", file, 3 },
    go = { "delve", vim.fs.dirname(file), 7 },
    c = { "codelldb", vim.fn.getcwd() .. "/prog", 5 },
    rust = { "codelldb", vim.fn.getcwd() .. "/target/debug/fixture", 3 },
  }
  local case = assert(cases[ft], ft)
  local adapter, program, line = unpack(case)
  local log = {}
  if ft == "python" then
    local input = vim.ui.input
    vim.api.nvim_win_set_cursor(0, { line - 1, 0 })
    vim.ui.input = function(_, submit) submit("fixture value {value}") end
    vim.cmd.DapLogPoint()
    vim.api.nvim_win_set_cursor(0, { line, 0 })
    vim.ui.input = function(_, submit) submit("value == 41") end
    assert(vim.fn.maparg(vim.g.mapleader .. "dB", "n", false, true).callback)()
    vim.ui.input = input
    dap.listeners.before.event_output.fixture = function(_, body)
      log[#log + 1] = body.output
    end
  else
    vim.api.nvim_win_set_cursor(0, { line, 0 })
    dap.toggle_breakpoint()
  end
  local config = { type = adapter, name = "fixture", request = "launch", program = program, cwd = vim.fn.getcwd() }
  if ft == "python" then
    local root = vim.fn.getcwd()
    vim.cmd.cd(vim.fn.fnameescape(root .. "/sub"))
    local configs = dap.providers.configs["ide.project_launch_json"](vim.api.nvim_get_current_buf())
    assert(#configs == 1 and configs[1].name == "Project Python", "Project launch provider returned the wrong configurations")
    config = configs[1]
    assert(config.program == file and config.cwd == root and config.env.IDE_FIXTURE_PROJECT == vim.fs.basename(root),
      "Workspace placeholders did not use the launch file's project root")
    assert(vim.fn.getcwd() == root .. "/sub", "Project launch provider changed Neovim's working directory")
    if vim.env.NVIM_SMOKE_RELATIVE_PROGRAM == "1" then
      config.program = vim.fs.basename(file)
    elseif vim.env.NVIM_SMOKE_MODULE == "1" then
      config.program, config.module = nil, "main"
    end
    vim.cmd.edit(vim.fn.fnameescape(vim.fs.dirname(root) .. "/python-other/other.py"))
  end
  if adapter == "codelldb" then config.initCommands = { "settings set target.disable-aslr false" } end
  local started = vim.uv.hrtime()
  dap.run(config)
  assert(vim.wait(15000, function()
    local session = dap.session()
    return session and session.current_frame and session.current_frame.line == line
  end), "Debugger didn't reach breakpoint")
  local elapsed = (vim.uv.hrtime() - started) / 1e6
  assert(vim.g.ide_debug_active, "Debug state missing")
  assert(vim.wait(2500, function()
    local status = vim.api.nvim_eval_statusline(vim.o.statusline, { maxwidth = 160 })
    return status.str:find("DEBUG", 1, true) ~= nil
  end), "Evil-lualine did not render the debug indicator")
  local function view_open()
    return vim.iter(vim.api.nvim_list_wins()):any(function(win)
      return vim.bo[vim.api.nvim_win_get_buf(win)].filetype == "dap-view"
    end)
  end
  assert(view_open(), "Debug view did not open")
  dofile(vim.env.NVIM_SMOKE_CONFIG .. "/scripts/statusline-sample.lua")(ft .. " debugging")
  local session = dap.session()
  local value, eval_err
  session:evaluate({ expression = "value", context = "watch", frameId = session.current_frame.id }, function(e, result)
    value, eval_err = result and result.result, e
  end)
  assert(vim.wait(3000, function() return value or eval_err end), "Variable inspection timed out")
  assert(not eval_err and value:find("41", 1, true), vim.inspect({ value, eval_err }))
  if ft == "python" then
    local environment, environment_error
    session:evaluate({
      expression = "(__import__('os').getenv('IDE_FIXTURE_PROJECT'), __import__('os').getenv('IDE_FIXTURE_ENVFILE'), __import__('sys').executable)",
      context = "watch",
      frameId = session.current_frame.id,
    }, function(e, result)
      environment, environment_error = result and result.result, e
    end)
    assert(vim.wait(3000, function() return environment or environment_error end), "Debuggee environment inspection timed out")
    local expected = ("('python', 'from-env-file', '%s/.venv/bin/python')"):format(vim.fs.dirname(file))
    assert(not environment_error and environment == expected,
      "Debuggee did not receive launch.json and env-file settings: " .. vim.inspect({ environment, environment_error }))
    assert(vim.wait(3000, function()
      local output = table.concat(log)
      return output:find("fixture value 40", 1, true) and output:find("fixture value 41", 1, true)
    end), "Logpoint did not emit both values without stopping")
    print("Python conditional breakpoint and logpoint passed")
  end
  dap.step_over()
  assert(vim.wait(5000, function()
    return session.current_frame and session.current_frame.line > line
  end), "Step over did not advance")
  if ft == "python" then
    local destination = vim.api.nvim_buf_line_count(0)
    vim.api.nvim_win_set_cursor(0, { destination, 0 })
    assert(vim.fn.maparg(vim.g.mapleader .. "dC", "n", false, true).callback)()
    assert(vim.wait(5000, function()
      return session.current_frame and session.current_frame.line == destination
    end), "Run to cursor did not stop at the destination")
    print("Python run to cursor passed")
  end
  dap.terminate()
  assert(vim.wait(5000, function() return not dap.session() and not vim.g.ide_debug_active end), "Debugger did not terminate")
  assert(vim.wait(3000, function() return not view_open() end), "Debug view did not close")
  print(("%s debug passed (first breakpoint %.1f ms)"):format(ft, elapsed))
end, debug.traceback)
if not ok then
  io.stderr:write(err .. "\n" .. vim.fn.execute("messages") .. "\n")
  vim.cmd("cquit 1")
end
vim.cmd("qa!")

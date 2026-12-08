local function pytest()
  local buf = vim.api.nvim_get_current_buf()
  local file = vim.api.nvim_buf_get_name(buf)
  vim.api.nvim_win_set_cursor(0, { 2, 0 })
  local test = require("neotest")
  local function check(action, expected)
    vim.b[buf].ide_test_status = nil
    action()
    assert(vim.wait(12000, function()
      local status = vim.b[buf].ide_test_status
      return status and status ~= "TEST"
    end), "Pytest did not report a result")
    assert(vim.b[buf].ide_test_status == expected, vim.inspect(vim.b[buf].ide_test_status))
  end
  vim.cmd("Task concurrent")
  check(function()
    test.run.run()
    assert(vim.wait(3000, function()
      if vim.b[buf].ide_build_status ~= "BUILD" or vim.b[buf].ide_test_status ~= "TEST" then return false end
      require("lualine").refresh({ force = true, place = { "statusline" } })
      local status = vim.api.nvim_eval_statusline(vim.o.statusline, { maxwidth = 160 }).str
      return status:find("BUILD", 1, true) and status:find("TEST", 1, true)
    end), "Statusline did not show concurrent task and pytest states")
    dofile(vim.env.NVIM_SMOKE_CONFIG .. "/scripts/statusline-sample.lua")("concurrent task and pytest")
  end, "TEST OK")
  vim.cmd.BuildStop()
  check(function() test.run.run_last() end, "TEST OK")
  check(function() test.run.run(file) end, "TEST FAILED")
  assert(vim.wait(5000, function()
    return vim.iter(vim.fn.getqflist()):any(function(item) return item.bufnr == buf end)
  end), "Pytest failure missing from quickfix")
  local dap = require("dap")
  dap.toggle_breakpoint()
  test.run.run({ strategy = "dap" })
  assert(vim.wait(12000, function()
    local session = dap.session()
    return session and session.current_frame and session.current_frame.line == 2
  end), "Nearest pytest test did not hit its breakpoint")
  dap.continue()
  assert(vim.wait(5000, function() return not dap.session() end), "Pytest DAP did not terminate")
  print("Pytest nearest, rerun, failing-file, quickfix and debug workflows passed through Neotest")
end

local function cmake()
  local buf = vim.api.nvim_get_current_buf()
  assert(vim.deep_equal(vim.fn.getcompletion("Build configure ", "cmdline"), { "debug" }),
    "Configure completion did not find the visible preset in the included file")
  assert(vim.deep_equal(vim.fn.getcompletion("Build preset ", "cmdline"), { "local-debug" }),
    "Build completion did not find the user preset")
  local function client(buffer)
    return vim.iter(vim.lsp.get_clients({ bufnr = buffer, name = "clangd" })):find(function(active)
      return not active:is_stopped()
    end)
  end
  local line, column
  for index, text in ipairs(vim.api.nvim_buf_get_lines(buf, 0, -1, false)) do
    column = text:find("fixture%.")
    if column then
      line, column = index - 1, column + #"fixture." - 1
      break
    end
  end
  assert(line)
  local function complete(name)
    local clangd = client(buf)
    if not clangd then return false end
    local response = clangd:request_sync("textDocument/completion", {
      textDocument = vim.lsp.util.make_text_document_params(buf),
      position = { line = line, character = column },
    }, 1000, buf)
    local items = response and response.result
    return type(items) == "table" and vim.iter(items.items or items):any(function(item)
      return vim.trim(item.label) == name
    end)
  end
  assert(vim.wait(4000, function() return complete("fallback_member") end, 100),
    "clangd did not start with fallback completion")
  local old = client(buf).id
  vim.cmd.edit("peer.c")
  local peer = vim.api.nvim_get_current_buf()
  vim.cmd.edit("../cmake-peer/other.c")
  local outside = vim.api.nvim_get_current_buf()
  assert(vim.wait(4000, function() return client(peer) and client(outside) end))
  local outside_client = client(outside).id
  assert(client(peer).id == old and outside_client ~= old)
  vim.cmd.buffer(buf)
  vim.cmd("Build configure debug")
  vim.cmd.buffer(outside)
  assert(vim.wait(12000, function() return vim.b[buf].ide_build_status == "BUILD OK" end),
    vim.inspect(vim.fn.getqflist({title=1,items=1})))
  local configured_at = vim.uv.hrtime()
  assert(vim.wait(2500, function() return complete("configured_member") end, 50),
    "The open CMake buffer did not pick up configured completion after configure")
  local refreshed = client(buf).id
  assert(refreshed ~= old and client(peer).id == refreshed, "The project's open buffers did not reattach together")
  assert(client(outside).id == outside_client and vim.api.nvim_get_current_buf() == outside,
    "Configuring one project disturbed the active buffer or its clangd client")
  print(("Open-buffer clangd picked up preset compiler flags in %.1f ms after configure"):format((vim.uv.hrtime() - configured_at) / 1e6))
  vim.cmd.buffer(buf)
  for _, command in ipairs({ "Build configure debug", "Build", "Build preset local-debug", "Task test", "Build debug", "Build release" }) do
    vim.cmd(command)
    assert(vim.wait(12000, function() return vim.b[buf].ide_build_status ~= "BUILD" end))
    assert(vim.b[buf].ide_build_status == "BUILD OK", vim.inspect(vim.fn.getqflist({title=1,items=1})))
  end
  assert(client(buf).id == refreshed and client(outside).id == outside_client,
    "Unchanged or non-selected build trees restarted clangd")
  for _, variant in ipairs({ "debug", "release" }) do
    local dir = "build/" .. variant
    assert(vim.fn.executable(dir .. "/bin/nested/sample") == 1, "Cold " .. variant .. " build produced no executable")
    local cache = table.concat(vim.fn.readfile(dir .. "/CMakeCache.txt"), "\n")
    local expected = variant == "debug" and "Debug" or "Release"
    assert(cache:find("CMAKE_BUILD_TYPE:STRING=" .. expected, 1, true), "Incorrect " .. variant .. " configuration")
  end
  assert(vim.fn.executable("artifacts/debug-tree/bin/nested/sample") == 1)
  assert(vim.deep_equal(vim.fn.getcompletion("Run artifacts/debug-tree/bin/nested/sa", "cmdline"),
    { "artifacts/debug-tree/bin/nested/sample" }), "Run completion did not find the nested preset executable")
  assert(vim.uv.fs_readlink("compile_commands.json") == "artifacts/debug-tree/compile_commands.json",
    "Debug or Release builds replaced the preset compilation database")
  local clangd = vim.system({ "clangd", "--check=" .. vim.api.nvim_buf_get_name(buf) }, { text = true }):wait(10000)
  assert(clangd.code == 0 and (clangd.stderr or ""):find("Loaded compilation database", 1, true),
    "clangd did not discover the CMake flags: " .. tostring(clangd.stderr))
  local expected = vim.fn.getcwd() .. "/build/release/bin/nested/sample"
  local select = vim.ui.select
  vim.ui.select = function(items, _, callback)
    assert(#items == 3 and vim.tbl_contains(items, expected), "Run picker missed CMake outputs: " .. vim.inspect(items))
    callback(expected)
  end
  local ok, err = pcall(vim.cmd.Run)
  vim.ui.select = select
  assert(ok, err)
  local terminal_buf = vim.api.nvim_get_current_buf()
  assert(vim.bo[terminal_buf].buftype == "terminal")
  assert(vim.wait(5000, function()
    return vim.iter(vim.api.nvim_buf_get_lines(terminal_buf, 0, -1, false)):any(function(line)
      return line:find("RELEASE_FIXTURE", 1, true)
    end)
  end), "Run did not launch the selected Release executable")
  print("Cold Debug and Release CMake builds, presets and the CTest task passed")
end

local function gtest()
  local test = require("neotest")
  local buf = vim.api.nvim_get_current_buf()
  local source_win = vim.api.nvim_get_current_win()
  local file = vim.api.nvim_buf_get_name(buf)
  vim.cmd.Build()
  assert(vim.wait(25000, function() return vim.b[buf].ide_build_status ~= "BUILD" end))
  assert(vim.b[buf].ide_build_status == "BUILD OK", vim.inspect(vim.fn.getqflist({ title = 1, items = 1 })))
  test.summary.open()
  assert(vim.wait(5000, function()
    for _, win in ipairs(vim.api.nvim_list_wins()) do
      if vim.bo[vim.api.nvim_win_get_buf(win)].filetype == "neotest-summary" then
        vim.api.nvim_set_current_win(win)
        return true
      end
    end
  end))
  assert(vim.wait(5000, function()
    return vim.bo.filetype == "neotest-summary" and vim.fn.exists(":ConfigureGtest") == 2
      and table.concat(vim.api.nvim_buf_get_lines(0,0,-1,false), "\n"):find("sample_test.cpp", 1, true)
  end), "GoogleTest summary missing source")
  vim.cmd.ConfigureGtestAll()
  local registry = require("neotest-gtest.executables.global_registry"):for_dir(vim.fn.getcwd())
  assert(vim.wait(5000, function()
    return registry:configured_executable_for(file)
  end), "CTest executable assignment did not finish")
  vim.api.nvim_set_current_win(source_win)
  test.run.run(file)
  assert(vim.wait(12000, function() return vim.b[buf].ide_test_status and vim.b[buf].ide_test_status ~= "TEST" end))
  assert(vim.b[buf].ide_test_status == "TEST OK", vim.inspect(vim.b[buf].ide_test_status))
  local dap = require("dap")
  vim.api.nvim_win_set_cursor(source_win, { 5, 0 })
  dap.toggle_breakpoint()
  test.run.run({ strategy = "dap" })
  assert(vim.wait(15000, function()
    local session = dap.session()
    return session and session.current_frame and session.current_frame.line == 5
  end), "Nearest GoogleTest test did not hit its breakpoint")
  local session = dap.session()
  local value, eval_err
  session:evaluate({ expression = "value", frameId = session.current_frame.id, context = "watch" }, function(err, result)
    value, eval_err = result and result.result, err
  end)
  assert(vim.wait(3000, function() return value or eval_err end), "C++ variable evaluation timed out")
  assert(not eval_err and value == "41", vim.inspect({ value, eval_err }))
  dap.terminate()
  assert(vim.wait(5000, function() return not dap.session() end), "GoogleTest DAP did not terminate")
  print("C++ build, GoogleTest run and live test debugging passed")
end

local checks = { pytest = pytest, cmake = cmake, gtest = gtest }
local ok, err = xpcall(assert(checks[vim.env.NVIM_SMOKE_ACTION]), debug.traceback)
if not ok then
  io.stderr:write(err .. "\n")
  vim.cmd("cquit 1")
end
vim.cmd("qa!")

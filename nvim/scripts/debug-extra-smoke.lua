local function core_dump()
  local dap = require("dap")
  local config = vim.iter(dap.configurations.c):find(function(x) return x.name == "Load Core Dump" end)
  vim.cmd.cd(vim.fn.fnameescape(vim.fs.dirname(vim.fn.getcwd())))
  vim.fn.input = function() return vim.fs.basename(vim.env.NVIM_SMOKE_CORE) end
  dap.run(assert(config), { filetype = "c" })
  assert(vim.wait(12000, function()
    local session = dap.session()
    return session and session.current_frame and session.current_frame.line == 5
  end), "CodeLLDB did not load the core at the expected frame")
  local eval
  local session = dap.session()
  session:evaluate({expression="value",frameId=session.current_frame.id,context="watch"},function(_,result)
    eval=result and result.result
  end)
  assert(vim.wait(3000,function()return eval end) and eval=="41", vim.inspect(eval))
  dap.terminate()
  assert(vim.wait(5000,function()return not dap.session() end))
  print("CodeLLDB inspected the core dump and read value = 41")
end

local function attach()
  local process = vim.system({ vim.fn.getcwd() .. "/attach" })
  local ok, err = xpcall(function()
    local dap = require("dap")
    local config = assert(vim.iter(dap.configurations.c):find(function(item)
      return item.name == "Attach to Process"
    end))
    config = vim.tbl_extend("force", config, { pid = process.pid, stopOnEntry = true })
    dap.run(config)
    assert(vim.wait(10000, function()
      local session = dap.session()
      return session and session.current_frame and vim.g.ide_debug_active
    end), "Could not attach to the fixture program")
    dap.disconnect({ terminateDebuggee = false })
    assert(vim.wait(5000, function() return not dap.session() and not vim.g.ide_debug_active end))
    assert(not process:is_closing(), "Detach stopped the program")
    print("CodeLLDB attached to and detached from a live fixture process")
  end, debug.traceback)
  if not process:is_closing() then process:kill(15) end
  assert(ok, err)
end

local ok, err = xpcall(vim.env.NVIM_SMOKE_CORE and core_dump or attach, debug.traceback)
if not ok then
  io.stderr:write(err .. "\n")
  vim.cmd("cquit 1")
end
vim.cmd("qa!")

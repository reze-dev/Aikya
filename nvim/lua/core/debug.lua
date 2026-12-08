local M = {}

local gdb_dap_supported = nil

function M.has_gdb_dap()
  if gdb_dap_supported ~= nil then
    return gdb_dap_supported
  end
  if vim.fn.executable("gdb") == 0 then
    gdb_dap_supported = false
    return false
  end
  local res = vim.system({ "gdb", "--version" }, { text = true }):wait()
  local major = res.code == 0 and tonumber((res.stdout or ""):match("GNU gdb.-(%d+)%.")) or 0
  gdb_dap_supported = (major or 0) >= 14
  return gdb_dap_supported
end

function M.check_adapter(executable)
  if vim.fn.executable(executable) == 0 then
    vim.notify("Debug adapter is missing: " .. executable .. ". See :checkhealth ide.", vim.log.levels.ERROR)
    return false
  end
  local tcp, err = vim.uv.new_tcp()
  if tcp then
    local bound
    bound, err = tcp:bind("127.0.0.1", 0)
    tcp:close()
    if bound then
      return true
    end
  end
  vim.notify("The debug adapter needs loopback sockets: " .. tostring(err), vim.log.levels.ERROR)
  return false
end

function M.server(executable, args, enrich_config)
  return function(callback)
    if M.check_adapter(executable) then
      callback({
        type = "server",
        port = "${port}",
        executable = { command = executable, args = args },
        enrich_config = enrich_config,
      })
    end
  end
end

function M.executable(command, args, opts)
  return function(callback)
    if vim.fn.executable(command) == 0 then
      vim.notify("Debug adapter is missing: " .. command .. ". See :checkhealth ide.", vim.log.levels.ERROR)
      return
    end
    callback(vim.tbl_extend("force", {
      type = "executable",
      command = vim.fn.exepath(command),
      args = args,
    }, opts or {}))
  end
end

return M

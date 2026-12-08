-- editor-rpc.lua · forward absolute paths to a live Neovim over RPC.
--
-- Run as:
--   nvim --headless -u NONE -i NONE -l editor-rpc.lua SOCKET PATH...
--
-- Filenames travel as MessagePack string arguments to nvim_exec_lua. They are
-- never interpolated into Lua or a shell command, so embedded newlines,
-- trailing newlines, spaces, quotes and leading dashes round-trip exactly.
-- The remote code only builds buffers (bufadd/bufload) and, when the current
-- buffer is unmodified, makes the first added file current. A modified current
-- buffer is left alone rather than being discarded.

local sock = arg[1]
if not sock or sock == "" then
  io.stderr:write("editor-rpc: missing socket path\n")
  os.exit(2)
end

local paths = {}
for i = 2, #arg do
  paths[#paths + 1] = arg[i]
end
if #paths == 0 then
  os.exit(0)
end

local ok, chan = pcall(vim.fn.sockconnect, "pipe", sock, { rpc = true })
if not ok or chan == 0 then
  io.stderr:write("editor-rpc: cannot connect to " .. sock .. "\n")
  os.exit(1)
end

local code = [[
local paths = {...}
local count = 0
local first = nil
for _, p in ipairs(paths) do
  local listed = vim.fn.bufadd(p)
  pcall(vim.fn.bufload, listed)
  if first == nil then first = listed end
  count = count + 1
end
if first ~= nil then
  local cur = vim.api.nvim_get_current_buf()
  local modified = vim.api.nvim_get_option_value("modified", { buf = cur })
  if not modified then
    pcall(vim.api.nvim_set_current_buf, first)
  end
end
return count
]]

local rok, res = pcall(vim.rpcrequest, chan, "nvim_exec_lua", code, paths)
vim.fn.chanclose(chan)
if not rok then
  io.stderr:write("editor-rpc: rpc failed: " .. tostring(res) .. "\n")
  os.exit(1)
end
os.exit(0)

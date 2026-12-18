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

local idx = 1
local line = tonumber(os.getenv("AIKYA_RPC_LINE") or "0") or 0
local col = tonumber(os.getenv("AIKYA_RPC_COL") or "0") or 0
while idx <= #arg do
  if arg[idx] == "--line" and arg[idx + 1] then
    line = tonumber(arg[idx + 1]) or 0
    idx = idx + 2
  elseif arg[idx] == "--column" and arg[idx + 1] then
    col = tonumber(arg[idx + 1]) or 0
    idx = idx + 2
  elseif arg[idx] == "--" then
    idx = idx + 1
    break
  else
    break
  end
end

local sock = arg[idx]
if not sock or sock == "" then
  io.stderr:write("editor-rpc: missing socket path\n")
  os.exit(2)
end

local paths = {}
for i = idx + 1, #arg do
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
local argv = {...}
local line = tonumber(argv[1]) or 0
local col = tonumber(argv[2]) or 0
local count = 0
local first = nil
for i = 3, #argv do
  local p = argv[i]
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
    if line > 0 then
      local lcount = vim.api.nvim_buf_line_count(first)
      local target_line = math.min(math.max(1, math.floor(line)), math.max(1, lcount))
      local target_col = math.max(0, math.floor(col > 0 and (col - 1) or 0))
      pcall(vim.api.nvim_win_set_cursor, 0, { target_line, target_col })
    end
  end
end
return count
]]

local rpc_args = { line, col }
for _, p in ipairs(paths) do
  rpc_args[#rpc_args + 1] = p
end
local rok, res = pcall(vim.rpcrequest, chan, "nvim_exec_lua", code, rpc_args)
vim.fn.chanclose(chan)
if not rok then
  io.stderr:write("editor-rpc: rpc failed: " .. tostring(res) .. "\n")
  os.exit(1)
end
os.exit(0)

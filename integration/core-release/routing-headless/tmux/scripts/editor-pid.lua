-- editor-pid.lua · query the live OS PID of a Neovim instance over RPC.
--
-- Run as:
--   nvim --headless -u NONE -i NONE -l editor-pid.lua SOCKET
--
-- Connects directly over the named Unix pipe with { rpc = true } and invokes
-- nvim_exec_lua without shell or Ex-command interpolation. Outputs only the
-- base-10 numeric PID on stdout; fails closed with non-zero status on any
-- connection, RPC, or type validation error.

local sock = arg[1]
if not sock or sock == "" or #arg > 1 then
  io.stderr:write("editor-pid: expected exactly one socket path\n")
  os.exit(2)
end

local ok, chan = pcall(vim.fn.sockconnect, "pipe", sock, { rpc = true })
if not ok or type(chan) ~= "number" or chan <= 0 then
  io.stderr:write("editor-pid: cannot connect to " .. sock .. "\n")
  os.exit(1)
end

local rok, pid = pcall(vim.rpcrequest, chan, "nvim_exec_lua", "return vim.fn.getpid()", {})
pcall(vim.fn.chanclose, chan)

if not rok or type(pid) ~= "number" or pid <= 0 or pid ~= math.floor(pid) then
  io.stderr:write("editor-pid: invalid pid rpc response: " .. tostring(pid) .. "\n")
  os.exit(1)
end

io.stdout:write(string.format("%d\n", pid))
io.stdout:flush()
os.exit(0)

-- theme-rpc.lua · synchronously apply Base46 theme to a live Neovim over RPC.
--
-- Run as:
--   nvim --headless -u NONE -i NONE -l theme-rpc.lua SOCKET THEME
local sock = arg[1]
local theme = arg[2]
if not sock or sock == "" or not theme or theme == "" or #arg > 2 then
  io.stderr:write("theme-rpc: expected SOCKET THEME\n")
  os.exit(2)
end

local ok, chan = pcall(vim.fn.sockconnect, "pipe", sock, { rpc = true })
if not ok or type(chan) ~= "number" or chan <= 0 then
  io.stderr:write("theme-rpc: cannot connect to " .. sock .. "\n")
  os.exit(1)
end

local code = [[
local theme = ...
local ok, mod = pcall(require, "core.theme")
if not ok or type(mod) ~= "table" or type(mod.apply) ~= "function" then
  return false
end
local applied = mod.apply(theme)
if package.loaded.lualine then
  pcall(require("lualine").refresh, { place = { "statusline" } })
end
pcall(vim.cmd, "redrawstatus!")
return applied == true
]]

local rok, res = pcall(vim.rpcrequest, chan, "nvim_exec_lua", code, { theme })
pcall(vim.fn.chanclose, chan)
if not rok or res ~= true then
  io.stderr:write("theme-rpc: rpc failed: " .. tostring(res) .. "\n")
  os.exit(1)
end
os.exit(0)

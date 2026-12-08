-- nvim_query.lua · headless RPC inspection helper for verification tests only.
local sock = arg[1]
local mode = arg[2]
if not sock or sock == "" then
  io.stderr:write("nvim_query: missing socket\n")
  os.exit(2)
end
local ok, chan = pcall(vim.fn.sockconnect, "pipe", sock, { rpc = true })
if not ok or type(chan) ~= "number" or chan <= 0 then
  io.stderr:write("nvim_query: cannot connect to " .. sock .. "\n")
  os.exit(1)
end

local code
if mode == "current" then
  code = "return vim.json.encode(vim.fn.bufname('%'))"
else
  code = [[
    local names = {}
    for _, b in ipairs(vim.api.nvim_list_bufs()) do
      if vim.api.nvim_buf_is_valid(b) then
        names[#names + 1] = vim.api.nvim_buf_get_name(b)
      end
    end
    return vim.json.encode(names)
  ]]
end

local rok, res = pcall(vim.rpcrequest, chan, "nvim_exec_lua", code, {})
pcall(vim.fn.chanclose, chan)
if not rok or type(res) ~= "string" then
  io.stderr:write("nvim_query: rpc failed: " .. tostring(res) .. "\n")
  os.exit(1)
end
io.stdout:write(res .. "\n")
io.stdout:flush()
os.exit(0)

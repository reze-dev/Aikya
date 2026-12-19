-- Compatibility shim for legacy michi_theme RPC callers (D-07).
local core_theme = require("core.theme")

local M = {}

function M.apply(variant)
  local ok = core_theme.apply(variant)
  if ok then
    pcall(core_theme.write_base46_theme, core_theme.variant_to_theme(variant))
  end
  return ok
end

function M.setup()
  return core_theme.setup()
end

return M

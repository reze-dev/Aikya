-- Nix/NVF theme wrapper bridging core.aikya_base46_theme, XDG theme-switch state,
-- michi_theme callers, and deterministic rose-pine fallback.
local inner = require("core.aikya_base46_theme")

local M = setmetatable({}, { __index = inner })

local function xdg_state_home()
  return vim.env.XDG_STATE_HOME or vim.fs.joinpath(vim.env.HOME or "", ".local", "state")
end

local function read_trimmed(path)
  if path == "" or vim.fn.filereadable(path) ~= 1 then
    return nil
  end
  local lines = vim.fn.readfile(path)
  local val = lines and lines[1] and vim.trim(lines[1]) or ""
  if val ~= "" then
    return val
  end
  return nil
end

function M.variant_to_theme(variant)
  if variant == "light" or variant == "rose-pine-dawn" or variant == "rosepine-dawn" then
    return "rosepine-dawn"
  end
  if variant == "dark" or variant == "rose-pine" or variant == "rosepine" then
    return "rosepine"
  end
  return variant
end

function M.read_base46_theme()
  local app_saved = read_trimmed(inner.base46_state_file)
  if app_saved then
    return M.variant_to_theme(app_saved)
  end

  local shared_b46 = read_trimmed(vim.fs.joinpath(xdg_state_home(), "nvim", "base46-theme"))
  if shared_b46 then
    return M.variant_to_theme(shared_b46)
  end

  local variant = read_trimmed(vim.fs.joinpath(xdg_state_home(), "aikya", "theme-variant"))
  if variant then
    return M.variant_to_theme(variant)
  end

  local default_theme = vim.g.aikya_default_theme
  if type(default_theme) == "string" and default_theme ~= "" then
    return M.variant_to_theme(default_theme)
  end

  return inner.DEFAULT_THEME or "rosepine"
end

inner.read_base46_theme = M.read_base46_theme

function M.apply(theme)
  local target = M.variant_to_theme(theme)
  if inner.apply(target) then
    return true
  end

  local fallback = target == "rosepine-dawn" and "rose-pine-dawn" or "rose-pine"
  local ok_rp, rp = pcall(require, "rose-pine")
  if ok_rp and type(rp.setup) == "function" then
    pcall(rp.setup, {
      variant = target == "rosepine-dawn" and "dawn" or "main",
      dark_variant = "main",
    })
  end
  return pcall(vim.cmd.colorscheme, fallback)
end

inner.apply = M.apply

function M.setup()
  local target = M.read_base46_theme()
  M.apply(target)
end

return M

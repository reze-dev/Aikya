local M = {}

M.CACHE_VERSION = 3
M.DEFAULT_THEME = "rosepine"
M.TRANSPARENCY = true
M.INTEGRATIONS = {
  "defaults",
  "syntax",
  "treesitter",
  "semantic_tokens",
  "lsp",
  "whichkey",
  "git",
  "gitsigns",
  "bufferline",
  "devicons",
  "blink",
  "neotest",
  "dap",
  "blankline",
  "flash",
  "mason",
  "todo",
  "trouble",
  "snacks-dashboard",
}

M.base46_state_file = vim.fn.stdpath("state") .. "/base46-theme"
M.cache_dir = vim.fn.stdpath("cache") .. "/base46"

local active_palette = nil
local applying_from_cache = false

local TERM_KEYS = {
  "base01", "base08", "base0B", "base0A", "base0D", "base0E", "base0C", "base05",
  "base03", "base08", "base0B", "base0A", "base0D", "base0E", "base0C", "base07",
}

function M.read_base46_theme()
  if vim.fn.filereadable(M.base46_state_file) ~= 1 then
    return nil
  end
  local lines = vim.fn.readfile(M.base46_state_file)
  local theme = type(lines[1]) == "string" and vim.trim(lines[1]) or nil
  return theme and theme ~= "" and theme or nil
end

function M.write_base46_theme(theme)
  if type(theme) ~= "string" or theme == "" then
    return false
  end
  local dir = vim.fn.fnamemodify(M.base46_state_file, ":h")
  if not vim.uv.fs_stat(dir) then
    vim.fn.mkdir(dir, "p")
  end
  return vim.fn.writefile({ theme }, M.base46_state_file) == 0
end

local function cache_path(theme)
  return M.cache_dir .. "/" .. theme .. ".luac"
end

local function base46_stamp()
  local dir = package.loaded["core.pack"] and require("core.pack").dir("base46")
  if not dir then
    return "unknown"
  end
  local st = vim.uv.fs_stat(dir .. "/lua/base46/init.lua")
  return st and (tostring(st.mtime.sec) .. ":" .. tostring(st.size)) or "unknown"
end

local function mix_hex(a, b, weight)
  local function rgb(hex)
    return tonumber(hex:sub(2, 3), 16), tonumber(hex:sub(4, 5), 16), tonumber(hex:sub(6, 7), 16)
  end
  if type(a) ~= "string" or type(b) ~= "string" or #a ~= 7 or #b ~= 7 then
    return a
  end
  local ar, ag, ab = rgb(a)
  local br, bg, bb = rgb(b)
  local w = weight / 100
  local r = math.floor(ar * (1 - w) + br * w + 0.5)
  local g = math.floor(ag * (1 - w) + bg * w + 0.5)
  local bl = math.floor(ab * (1 - w) + bb * w + 0.5)
  return string.format("#%02x%02x%02x", r, g, bl)
end

local function unified_overrides(base30, base16)
  local fg_border = base30.grey_fg2 or base30.blue
  local cursor_bg = base30.black2 or base16.base01
  local bg_float = M.TRANSPARENCY and "NONE" or (base30.darker_black or base30.black)
  local diag_err_bg = mix_hex(base30.red, base30.black, 88)
  local diag_warn_bg = mix_hex(base30.yellow, base30.black, 88)
  local diag_info_bg = mix_hex(base30.cyan or base30.green, base30.black, 88)
  local diag_hint_bg = mix_hex(base30.purple, base30.black, 88)

  return {
    -- Cohesive float borders & cursor line readability under transparency
    FloatBorder = { fg = fg_border, bg = bg_float },
    FloatTitle = { fg = base30.blue, bg = bg_float, bold = true },
    WinSeparator = { fg = base30.line },
    FoldColumn = { fg = base30.light_grey, bg = "NONE" },
    CursorLine = { bg = cursor_bg },
    LspInfoBorder = { link = "FloatBorder" },

    -- Diagnostics virtual text & floats
    DiagnosticVirtualTextError = { fg = base30.red, bg = diag_err_bg },
    DiagnosticVirtualTextWarn = { fg = base30.yellow, bg = diag_warn_bg },
    DiagnosticVirtualTextInfo = { fg = base30.cyan or base30.green, bg = diag_info_bg },
    DiagnosticVirtualTextHint = { fg = base30.purple, bg = diag_hint_bg },

    -- Bufferline active indicator fix (base46 defaults fg == bg)
    BufferLineIndicatorSelected = { fg = base30.blue, bg = base30.black },
    BufferLineError = { fg = base30.red, bg = base30.black2 },
    BufferLineErrorDiagnostic = { fg = base30.red, bg = base30.black2 },
    BufferLineWarning = { fg = base30.yellow, bg = base30.black2 },
    BufferLineWarningDiagnostic = { fg = base30.yellow, bg = base30.black2 },

    -- Completion & Which-Key border harmony
    BlinkCmpMenuBorder = { link = "FloatBorder" },
    BlinkCmpDocBorder = { link = "FloatBorder" },
    BlinkCmpSignatureHelpBorder = { link = "FloatBorder" },
    WhichKeyNormal = { link = "NormalFloat" },
    WhichKeyBorder = { link = "FloatBorder" },
    WhichKeyTitle = { link = "FloatTitle" },

    -- Oil filesystem highlights
    OilDir = { link = "Directory" },
    OilLink = { link = "Special" },
    OilCopy = { link = "DiffAdd" },
    OilMove = { link = "DiffChange" },
    OilDelete = { link = "DiffDelete" },
    OilCreate = { link = "DiffAdd" },
    OilChange = { link = "DiffChange" },
    OilTrash = { link = "DiagnosticWarn" },
    OilRestore = { link = "DiagnosticInfo" },
    OilPurge = { link = "DiagnosticError" },
    OilPermissions = { link = "Comment" },
    OilSize = { link = "Number" },

    -- Harpoon & DAP
    HarpoonWindow = { link = "NormalFloat" },
    HarpoonBorder = { link = "FloatBorder" },
    HarpoonTitle = { link = "FloatTitle" },
    DapStoppedLine = { link = "Visual" },

    -- Snacks (picker, notifier, input, dashboard, indent)
    SnacksNotifierInfo = { link = "NormalFloat" },
    SnacksNotifierWarn = { link = "NormalFloat" },
    SnacksNotifierError = { link = "NormalFloat" },
    SnacksNotifierBorderInfo = { link = "DiagnosticInfo" },
    SnacksNotifierBorderWarn = { link = "DiagnosticWarn" },
    SnacksNotifierBorderError = { link = "DiagnosticError" },
    SnacksPickerBorder = { link = "FloatBorder" },
    SnacksPickerInputBorder = { link = "FloatBorder" },
    SnacksPickerPreviewBorder = { link = "FloatBorder" },
    SnacksPickerTitle = { link = "FloatTitle" },
    SnacksPickerInputTitle = { link = "FloatTitle" },
    SnacksPickerPreviewTitle = { link = "FloatTitle" },
    SnacksPickerMatch = { link = "Special" },
    SnacksPickerDir = { link = "Comment" },
    SnacksPickerPrompt = { link = "Special" },
    SnacksInputNormal = { link = "NormalFloat" },
    SnacksInputBorder = { link = "FloatBorder" },
    SnacksInputTitle = { link = "FloatTitle" },
    SnacksDashboardHeader = { fg = base30.blue, bold = true },
    SnacksDashboardKey = { fg = base30.purple, bold = true },
    SnacksDashboardIcon = { fg = base30.cyan },
    SnacksDashboardDesc = { fg = base30.white },
    SnacksDashboardFooter = { fg = base30.light_grey, italic = true },
  }
end

local function serialize_value(v)
  local t = type(v)
  if t == "string" then
    return string.format("%q", v)
  elseif t == "number" or t == "boolean" then
    return tostring(v)
  elseif t == "table" then
    local parts = {}
    local keys = vim.tbl_keys(v)
    table.sort(keys, function(a, b) return tostring(a) < tostring(b) end)
    for _, k in ipairs(keys) do
      local key_str = type(k) == "number" and ("[" .. k .. "]") or ("[" .. string.format("%q", k) .. "]")
      parts[#parts + 1] = key_str .. "=" .. serialize_value(v[k])
    end
    return "{" .. table.concat(parts, ",") .. "}"
  end
  return "nil"
end

local function ensure_base46()
  local base46 = package.loaded.base46
  if not base46 then
    local pack = package.loaded["core.pack"]
    if pack and not pack.load("base46") then
      return nil
    end
    base46 = require("base46")
    local integrations = {}
    for name in pairs(base46.opts.integrations) do
      integrations[name] = false
    end
    for _, name in ipairs(M.INTEGRATIONS) do
      integrations[name] = true
    end
    base46.setup({
      transparency = M.TRANSPARENCY,
      set_background = true,
      term_colors = true,
      integrations = integrations,
    })
  end
  return base46
end

function M.apply_custom_highlights(palette)
  if not palette or not palette.base_30 then
    return
  end
  local set_hl = vim.api.nvim_set_hl
  for group, opts in pairs(unified_overrides(palette.base_30, palette.base_16 or {})) do
    set_hl(0, group, opts)
  end
end

function M.compile(theme)
  local base46 = ensure_base46()
  if not base46 then
    return nil, "Base46 is unavailable. See :PackStatus for details"
  end
  local tbl = base46.theme_tables[theme] or base46.get_builtin_theme(theme)
  if not tbl then
    return nil, "Theme not found: " .. tostring(theme)
  end
  base46.theme_tables[theme] = tbl
  base46.current_theme = theme
  local prev_bg = vim.o.background
  vim.o.background = tbl.type or "dark"

  local highlights = {}
  for _, integ in ipairs(M.INTEGRATIONS) do
    local group_hls = base46.get_integration(integ)
    if group_hls then
      for hlname, hlopts in pairs(group_hls) do
        highlights[hlname] = hlopts
      end
    end
  end
  for hlname, hlopts in pairs(unified_overrides(tbl.base_30 or {}, tbl.base_16 or {})) do
    highlights[hlname] = hlopts
  end
  vim.o.background = prev_bg

  local term_colors = {}
  local base16 = tbl.base_16 or {}
  for i = 0, 15 do
    term_colors[i] = base16[TERM_KEYS[i + 1]]
  end

  local palette = {
    type = tbl.type or "dark",
    base_30 = tbl.base_30 or {},
    base_16 = base16,
  }

  local lines = {
    "return function()",
    ("local meta = { version = %d, transparency = %s, stamp = %q, jit = %q, theme = %q, bg = %q, palette = %s }"):format(
      M.CACHE_VERSION,
      tostring(M.TRANSPARENCY),
      base46_stamp(),
      jit.version,
      theme,
      palette.type,
      serialize_value(palette)
    ),
    "vim.cmd('hi clear')",
    ("vim.o.background = %q"):format(palette.type),
    ("vim.g.colors_name = %q"):format("base46-" .. theme),
    "local set_hl = vim.api.nvim_set_hl",
  }

  local hl_names = vim.tbl_keys(highlights)
  table.sort(hl_names)
  for _, hlname in ipairs(hl_names) do
    lines[#lines + 1] = ("set_hl(0,%q,%s)"):format(hlname, serialize_value(highlights[hlname]))
  end
  for i = 0, 15 do
    if term_colors[i] then
      lines[#lines + 1] = ("vim.g.terminal_color_%d = %q"):format(i, term_colors[i])
    end
  end
  lines[#lines + 1] = "return meta"
  lines[#lines + 1] = "end"

  local source = table.concat(lines, "\n")
  local chunk, err = load(source, "base46:" .. theme)
  if not chunk then
    return nil, err
  end
  if not vim.uv.fs_stat(M.cache_dir) then
    vim.fn.mkdir(M.cache_dir, "p")
  end
  local ok_dump, bytecode = pcall(string.dump, chunk)
  if ok_dump and bytecode then
    local fh = io.open(cache_path(theme), "wb")
    if fh then
      fh:write(bytecode)
      fh:close()
    end
  end
  return chunk()
end

local function load_from_cache(theme)
  local path = cache_path(theme)
  if not vim.uv.fs_stat(path) then
    return nil
  end
  local ok_fn, loader = pcall(loadfile, path, "b")
  if not ok_fn or type(loader) ~= "function" then
    return nil
  end
  local ok_run, runner = pcall(loader)
  if not ok_run or type(runner) ~= "function" then
    return nil
  end
  -- Peek metadata by temporarily checking version/transparency/stamp without full run?
  -- Running compiled function is ~1ms; if stamp mismatches after load, recompile once.
  local ok_meta, meta = pcall(runner)
  if not ok_meta or type(meta) ~= "table"
      or meta.version ~= M.CACHE_VERSION
      or meta.transparency ~= M.TRANSPARENCY
      or meta.jit ~= jit.version
      or meta.stamp ~= base46_stamp() then
    return nil
  end
  return meta
end

function M.apply(theme, opts)
  opts = opts or {}
  local meta = not opts.recompile and load_from_cache(theme) or nil
  if not meta then
    local runner, err = M.compile(theme)
    if not runner then
      vim.notify("Base46 error: " .. tostring(err), vim.log.levels.WARN)
      return false
    end
    meta = runner()
  end

  active_palette = {
    name = theme,
    type = meta.bg,
    base_30 = meta.palette.base_30,
    base_16 = meta.palette.base_16,
  }
  if package.loaded.ibl then
    require("ibl").update()
  end
  if not opts.skip_autocmd then
    applying_from_cache = true
    vim.api.nvim_exec_autocmds("ColorScheme", { pattern = "base46-" .. theme, modeline = false })
    applying_from_cache = false
  end
  if package.loaded.lualine then
    pcall(require("lualine").refresh, { place = { "statusline" } })
  end
  return true
end

function M.on_colorscheme(name)
  if applying_from_cache then
    return
  end
  local base46 = package.loaded.base46
  if base46 then
    local tbl = base46.theme_tables[name] or (base46.get_builtin_theme and base46.get_builtin_theme(name))
    if tbl then
      active_palette = {
        name = name,
        type = tbl.type or "dark",
        base_30 = tbl.base_30 or {},
        base_16 = tbl.base_16 or {},
      }
      M.apply_custom_highlights(active_palette)
      if not vim.uv.fs_stat(cache_path(name)) then
        -- Populate cache lazily for fast startup next time if this theme becomes default.
        pcall(M.compile, name)
      end
      return
    end
  end
  if not active_palette or active_palette.name ~= name then
    M.apply(name, { skip_autocmd = true })
  end
end

function M.palette()
  if active_palette then
    return active_palette.base_30, active_palette.base_16, active_palette.type
  end
  local base46 = package.loaded.base46
  if base46 then
    local theme_name = base46.current_theme or (vim.g.colors_name and vim.g.colors_name:match("^base46%-(.+)$"))
    local tbl = theme_name and (base46.theme_tables[theme_name] or (base46.get_builtin_theme and base46.get_builtin_theme(theme_name)))
    if tbl then
      active_palette = {
        name = theme_name,
        type = tbl.type or "dark",
        base_30 = tbl.base_30 or {},
        base_16 = tbl.base_16 or {},
      }
      return active_palette.base_30, active_palette.base_16, active_palette.type
    end
  end
  return nil, nil, nil
end

function M.list_themes()
  if not ensure_base46() then
    return {}
  end
  local names = {}
  for _, path in ipairs(vim.api.nvim_get_runtime_file("colors/base46-*.lua", true)) do
    names[#names + 1] = vim.fn.fnamemodify(path, ":t:r"):sub(8)
  end
  table.sort(names)
  return names
end

function M.pick()
  local names = M.list_themes()
  if #names == 0 then
    vim.notify("No Base46 themes found on runtimepath", vim.log.levels.WARN)
    return
  end
  local original = (active_palette and active_palette.name) or M.read_base46_theme() or M.DEFAULT_THEME

  if package.loaded.snacks and Snacks.picker then
    local items = {}
    for _, name in ipairs(names) do
      items[#items + 1] = { text = name, theme = name }
    end
    local confirmed = false
    Snacks.picker.pick({
      title = "Base46 Themes",
      items = items,
      format = "text",
      layout = { preset = "select" },
      on_change = function(_, item)
        if item and item.theme then
          M.apply(item.theme)
        end
      end,
      on_close = function()
        if not confirmed and original then
          M.apply(original)
        end
      end,
      confirm = function(picker, item)
        confirmed = true
        picker:close()
        if item and item.theme then
          if M.apply(item.theme) and not M.write_base46_theme(item.theme) then
            vim.notify("Could not persist the Base46 theme", vim.log.levels.WARN)
          end
        end
      end,
    })
    return
  end

  vim.ui.select(names, { prompt = "Base46 theme" }, function(choice)
    if choice then
      if M.apply(choice) and not M.write_base46_theme(choice) then
        vim.notify("Could not persist the Base46 theme", vim.log.levels.WARN)
      end
    end
  end)
end

function M.setup()
  local group = vim.api.nvim_create_augroup("Base46Integration", { clear = true })
  vim.api.nvim_create_autocmd("ColorSchemePre", {
    pattern = "base46-*",
    group = group,
    once = true,
    callback = function()
      ensure_base46()
    end,
  })
  vim.api.nvim_create_autocmd("ColorScheme", {
    pattern = "base46-*",
    group = group,
    callback = function(ev)
      local name = ev.match:match("^base46%-(.+)$")
      if name then
        M.on_colorscheme(name)
      end
    end,
  })

  vim.api.nvim_create_user_command("NvChadTheme", M.pick, { desc = "Choose a Base46 colorscheme" })
  vim.api.nvim_create_user_command("Base46Compile", function(ev)
    local target = ev.args ~= "" and ev.args or (active_palette and active_palette.name) or M.DEFAULT_THEME
    if target == "all" then
      local names = M.list_themes()
      for _, name in ipairs(names) do
        M.compile(name)
      end
      vim.notify(("Compiled %d Base46 themes"):format(#names), vim.log.levels.INFO)
    else
      if M.apply(target, { recompile = true }) then
        vim.notify("Compiled Base46 theme: " .. target, vim.log.levels.INFO)
      end
    end
  end, {
    nargs = "?",
    complete = function()
      local items = M.list_themes()
      table.insert(items, 1, "all")
      return items
    end,
    desc = "Compile Base46 theme cache",
  })

  vim.keymap.set("n", "<leader>ut", "<cmd>NvChadTheme<cr>", { desc = "Choose Base46 theme" })
  local saved = M.read_base46_theme()
  local target = M.DEFAULT_THEME
  local b46_dir = package.loaded["core.pack"] and require("core.pack").dir("base46")
  if saved and (
    vim.uv.fs_stat(cache_path(saved)) ~= nil
    or (b46_dir and vim.uv.fs_stat(b46_dir .. "/lua/base46/themes/" .. saved .. ".lua") ~= nil)
    or #vim.api.nvim_get_runtime_file("colors/base46-" .. saved .. ".lua", false) > 0
  ) then
    target = saved
  end
  if not M.apply(target) then
    vim.cmd.colorscheme("habamax")
  end
end

return M

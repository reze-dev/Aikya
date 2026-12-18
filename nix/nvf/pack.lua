-- Nix/NVF offline adapter for core.pack.
-- Satisfies the same runtime API as nvim/lua/core/pack.lua using plugins
-- pre-provisioned in /nix/store by NVF (mnw start/opt pack directories),
-- without invoking vim.pack.add or Mason network installers.
local M = {}

local uv = vim.uv
local api = vim.api

local REPO_ALIASES = {
  ["ThePrimeagen/harpoon"] = "harpoon2",
  ["harpoon"] = "harpoon2",
  ["nvim-treesitter/nvim-treesitter"] = "nvim-treesitter",
  ["nvim-treesitter/nvim-treesitter-textobjects"] = "nvim-treesitter-textobjects",
}

local SKIP_REPOS = {
  ["mason-org/mason.nvim"] = true,
  ["WhoIsSethDaniel/mason-tool-installer.nvim"] = true,
  ["mason.nvim"] = true,
  ["mason-tool-installer.nvim"] = true,
}

local DEFAULT_MAIN = {
  ["blink.cmp"] = "blink.cmp",
  ["bufferline.nvim"] = "bufferline",
  ["conform.nvim"] = "conform",
  ["flash.nvim"] = "flash",
  ["gitsigns.nvim"] = "gitsigns",
  ["hardtime.nvim"] = "hardtime",
  ["indent-blankline.nvim"] = "ibl",
  ["lualine.nvim"] = "lualine",
  ["mini.ai"] = "mini.ai",
  ["mini.surround"] = "mini.surround",
  ["neotest"] = "neotest",
  ["nvim-autopairs"] = "nvim-autopairs",
  ["nvim-colorizer.lua"] = "colorizer",
  ["nvim-dap-view"] = "dap-view",
  ["nvim-dap-virtual-text"] = "nvim-dap-virtual-text",
  ["nvim-lint"] = "lint",
  ["nvim-web-devicons"] = "nvim-web-devicons",
  ["oil.nvim"] = "oil",
  ["persistence.nvim"] = "persistence",
  ["precognition.nvim"] = "precognition",
  ["snacks.nvim"] = "snacks",
  ["todo-comments.nvim"] = "todo-comments",
  ["trouble.nvim"] = "trouble",
  ["which-key.nvim"] = "which-key",
}

local NO_SETUP = {
  ["FixCursorHold.nvim"] = true,
  ["base46"] = true,
  ["friendly-snippets"] = true,
  ["guihua.lua"] = true,
  ["nui.nvim"] = true,
  ["nvim-nio"] = true,
  ["nvim-treesitter-textobjects"] = true,
  ["plenary.nvim"] = true,
  ["rose-pine"] = true,
  ["rustaceanvim"] = true,
  ["vim-tmux-navigator"] = true,
}

local registry = {}
local order = {}
local dir_cache = {}
local loading = {}
local loaded = {}
local pending_cmd_placeholders = {}
local module_index
local trigger_seq = 0
local total_setup_ms = 0

local function plugin_name(spec)
  if type(spec) == "string" then
    if REPO_ALIASES[spec] then
      return REPO_ALIASES[spec]
    end
    return spec:match("([^/]+)$") or spec
  end
  if spec.name and spec.name ~= "" then
    return REPO_ALIASES[spec.name] or spec.name
  end
  local repo = spec[1]
  if type(repo) == "string" then
    return REPO_ALIASES[repo] or repo:match("([^/]+)$") or repo
  end
  return nil
end

local function is_skipped(spec)
  if type(spec) == "string" then
    return SKIP_REPOS[spec] == true
  end
  local repo = spec[1]
  if SKIP_REPOS[repo] or (spec.name and SKIP_REPOS[spec.name]) then
    return true
  end
  if spec.enabled == false then
    return true
  end
  if type(spec.enabled) == "function" and not spec.enabled() then
    return true
  end
  if spec.cond == false then
    return true
  end
  if type(spec.cond) == "function" and not spec.cond() then
    return true
  end
  return false
end

local function resolve_dir(name)
  local canonical = REPO_ALIASES[name] or (type(name) == "string" and name:match("([^/]+)$")) or name
  if dir_cache[canonical] ~= nil then
    return dir_cache[canonical] or nil
  end

  local needle = "/" .. canonical
  for _, p in ipairs(api.nvim_list_runtime_paths()) do
    if p:sub(-#needle) == needle or p:match("/" .. vim.pesc(canonical) .. "%-[%w%.%-]+$") then
      dir_cache[canonical] = p
      return p
    end
  end

  for _, pp in ipairs(vim.opt.packpath:get()) do
    local pack_root = vim.fs.joinpath(pp, "pack")
    local handle = uv.fs_scandir(pack_root)
    if handle then
      while true do
        local pack_group, ptype = uv.fs_scandir_next(handle)
        if not pack_group then
          break
        end
        if ptype == "directory" then
          for _, kind in ipairs({ "start", "opt" }) do
            local candidate = vim.fs.joinpath(pack_root, pack_group, kind, canonical)
            if uv.fs_stat(candidate) then
              dir_cache[canonical] = candidate
              return candidate
            end
          end
        end
      end
    end
  end

  dir_cache[canonical] = false
  return nil
end

local function merge_spec(dst, src)
  for k, v in pairs(src) do
    if k ~= "dependencies" then
      dst[k] = v
    end
  end
  return dst
end

local function normalize(raw)
  if type(raw) ~= "table" then
    return
  end
  if raw[1] and type(raw[1]) == "string" then
    if is_skipped(raw) then
      return
    end
    local name = plugin_name(raw)
    if not name then
      return
    end
    local dep_names = {}
    if type(raw.dependencies) == "table" then
      for _, dep in ipairs(raw.dependencies) do
        if type(dep) == "string" then
          if not is_skipped(dep) then
            local dn = plugin_name(dep)
            if dn then
              table.insert(dep_names, dn)
              if not registry[dn] then
                local entry = { [1] = dep, name = dn, deps = {} }
                registry[dn] = entry
                table.insert(order, dn)
              end
            end
          end
        elseif type(dep) == "table" and not is_skipped(dep) then
          normalize(dep)
          local dn = plugin_name(dep)
          if dn then
            table.insert(dep_names, dn)
          end
        end
      end
    end
    local entry = registry[name]
    if not entry then
      entry = { deps = {} }
      registry[name] = entry
      table.insert(order, name)
    end
    merge_spec(entry, raw)
    entry.name = name
    for _, dn in ipairs(dep_names) do
      if not vim.tbl_contains(entry.deps, dn) then
        table.insert(entry.deps, dn)
      end
    end
    return
  end

  for _, item in ipairs(raw) do
    normalize(item)
  end
end

local function packadd(name)
  local dir = resolve_dir(name)
  if dir then
    for _, rtp in ipairs(api.nvim_list_runtime_paths()) do
      if rtp == dir then
        return true
      end
    end
  end
  local ok = pcall(vim.cmd.packadd, { vim.fn.escape(name, " "), bang = false })
  if ok and vim.v.vim_did_enter == 1 and dir and uv.fs_stat(dir .. "/after/plugin") then
    for _, path in ipairs(vim.fn.glob(dir .. "/after/plugin/**/*.{vim,lua}", false, true)) do
      pcall(vim.cmd.source, { path, magic = { file = false } })
    end
  end
  module_index = nil
  return ok or dir ~= nil
end

local function run_setup(name, spec)
  if NO_SETUP[name] and spec.config == nil then
    return true
  end

  local opts = spec.opts
  if type(opts) == "function" then
    opts = opts(spec, {})
  end

  if type(spec.config) == "function" then
    local ok, err = pcall(spec.config, spec, opts)
    if not ok then
      vim.notify(("aikya pack: error configuring %s: %s"):format(name, err), vim.log.levels.ERROR)
      return false
    end
    return true
  end

  if spec.config == false then
    return true
  end

  local mod_name = spec.main or DEFAULT_MAIN[name]
  if mod_name and (spec.opts ~= nil or spec.config == true or spec.main ~= nil) then
    local ok_req, mod = pcall(require, mod_name)
    if not ok_req then
      vim.notify(("aikya pack: failed requiring %s (%s): %s"):format(mod_name, name, mod), vim.log.levels.ERROR)
      return false
    end
    if type(mod) == "table" and type(mod.setup) == "function" then
      local ok_setup, err = pcall(mod.setup, opts or {})
      if not ok_setup then
        vim.notify(("aikya pack: setup error in %s: %s"):format(name, err), vim.log.levels.ERROR)
        return false
      end
    end
  end
  return true
end

function M.load(names)
  local list = type(names) == "table" and names or { names }
  local all_ok = true
  for _, raw_name in ipairs(list) do
    local name = REPO_ALIASES[raw_name] or (type(raw_name) == "string" and raw_name:match("([^/]+)$")) or raw_name
    if not name or SKIP_REPOS[name] then
      goto continue
    end
    if loaded[name] or loading[name] then
      goto continue
    end
    loading[name] = true
    local spec = registry[name] or { name = name, deps = {} }
    if spec.deps then
      for _, dep in ipairs(spec.deps) do
        M.load(dep)
      end
    end
    if pending_cmd_placeholders[name] then
      for _, cmd_name in ipairs(pending_cmd_placeholders[name]) do
        pcall(api.nvim_del_user_command, cmd_name)
      end
      pending_cmd_placeholders[name] = nil
    end
    packadd(name)
    local ok = run_setup(name, spec)
    loading[name] = nil
    loaded[name] = ok
    if not ok then
      all_ok = false
    end
    ::continue::
  end
  return all_ok
end

local function replay_key_rhs(rhs)
  if type(rhs) == "function" then
    return rhs()
  elseif type(rhs) == "string" then
    local cmd = rhs:match("^<[Cc][Mm][Dd]>(.*)<[Cc][Rr]>$") or rhs:match("^:(.*)<[Cc][Rr]>$")
    if cmd then
      vim.cmd(cmd)
      return
    end
    local keys = api.nvim_replace_termcodes(rhs, true, false, true)
    api.nvim_feedkeys(keys, "m", false)
  end
end

local function bind_lazy(name, spec)
  if type(spec.init) == "function" then
    local ok, err = pcall(spec.init, spec)
    if not ok then
      vim.notify(("aikya pack: init error in %s: %s"):format(name, err), vim.log.levels.WARN)
    end
  end

  local has_trigger = spec.event ~= nil or spec.cmd ~= nil or spec.keys ~= nil or spec.ft ~= nil
  if spec.lazy == false or (spec.lazy ~= true and not has_trigger) then
    return false
  end

  local function load_once()
    M.load(name)
  end

  if spec.event then
    local events = type(spec.event) == "table" and spec.event or { spec.event }
    local normal_events = {}
    local very_lazy = false
    for _, ev in ipairs(events) do
      if ev == "VeryLazy" then
        very_lazy = true
      else
        table.insert(normal_events, ev)
      end
    end
    if very_lazy then
      if vim.v.vim_did_enter == 1 then
        vim.schedule(load_once)
      else
        api.nvim_create_autocmd("UIEnter", {
          once = true,
          callback = function()
            vim.schedule(load_once)
          end,
        })
      end
    end
    if #normal_events > 0 then
      trigger_seq = trigger_seq + 1
      api.nvim_create_autocmd(normal_events, {
        group = api.nvim_create_augroup("AikyaNixPackEv_" .. trigger_seq, { clear = true }),
        once = true,
        callback = load_once,
      })
    end
  end

  if spec.ft then
    local fts = type(spec.ft) == "table" and spec.ft or { spec.ft }
    trigger_seq = trigger_seq + 1
    api.nvim_create_autocmd("FileType", {
      group = api.nvim_create_augroup("AikyaNixPackFt_" .. trigger_seq, { clear = true }),
      pattern = fts,
      once = true,
      callback = load_once,
    })
  end

  if spec.cmd then
    local cmds = type(spec.cmd) == "table" and spec.cmd or { spec.cmd }
    pending_cmd_placeholders[name] = pending_cmd_placeholders[name] or {}
    for _, cmd_name in ipairs(cmds) do
      table.insert(pending_cmd_placeholders[name], cmd_name)
      pcall(api.nvim_create_user_command, cmd_name, function(ev)
        M.load(name)
        local prefix = ev.bang and (cmd_name .. "!") or cmd_name
        local range = ""
        if ev.range == 1 then
          range = tostring(ev.line1)
        elseif ev.range == 2 then
          range = ("%d,%d"):format(ev.line1, ev.line2)
        end
        local cmdline = range .. prefix .. ((ev.args and ev.args ~= "") and (" " .. ev.args) or "")
        vim.cmd(cmdline)
      end, { nargs = "*", range = true, bang = true })
    end
  end

  return true
end

local function register_key_triggers()
  for _, name in ipairs(order) do
    local spec = registry[name]
    if spec.keys then
      local keys = type(spec.keys) == "table" and spec.keys or { spec.keys }
      for _, key in ipairs(keys) do
        if type(key) == "table" and key[1] then
          local lhs, rhs = key[1], key[2]
          local mode = key.mode or "n"
          local kopts = { desc = key.desc, silent = key.silent ~= false }
          if loaded[name] then
            if type(rhs) == "function" or type(rhs) == "string" then
              vim.keymap.set(mode, lhs, rhs, kopts)
            end
          elseif type(rhs) == "function" then
            vim.keymap.set(mode, lhs, function()
              if M.load(name) then
                return rhs()
              end
            end, kopts)
          elseif type(rhs) == "string" then
            vim.keymap.set(mode, lhs, function()
              if M.load(name) then
                replay_key_rhs(rhs)
              end
            end, kopts)
          end
        end
      end
    end
  end
end

local function build_module_index()
  local idx = {}
  for _, name in ipairs(order) do
    if not loaded[name] then
      local dir = resolve_dir(name)
      if dir then
        local lua_dir = dir .. "/lua"
        if uv.fs_stat(lua_dir) then
          for item, ftype in vim.fs.dir(lua_dir) do
            if ftype == "directory" then
              idx[item] = idx[item] or name
            elseif item:sub(-4) == ".lua" then
              local mod = item:sub(1, -5)
              idx[mod] = idx[mod] or name
            end
          end
        end
      end
    end
  end
  return idx
end

local function lua_autoloader(modname)
  local root = modname:match("^([^%.]+)")
  if not root then
    return nil
  end
  module_index = module_index or build_module_index()
  local plug = module_index[root]
  if not plug or loaded[plug] or loading[plug] then
    return nil
  end
  if not M.load(plug) then
    return nil
  end
  local existing = package.loaded[modname]
  if existing ~= nil then
    return function()
      return existing
    end
  end
  for i = 2, #package.loaders do
    local loader = package.loaders[i]
    if loader and loader ~= lua_autoloader then
      local res = loader(modname)
      if type(res) == "function" then
        return res
      end
    end
  end
  return nil
end

function M.setup(raw_specs)
  local started = uv.hrtime()
  normalize(raw_specs)

  local eager = {}
  for _, name in ipairs(order) do
    local spec = registry[name]
    if not bind_lazy(name, spec) then
      table.insert(eager, spec)
    end
  end

  table.sort(eager, function(a, b)
    return (a.priority or 50) > (b.priority or 50)
  end)

  for _, spec in ipairs(eager) do
    M.load(spec.name)
  end

  register_key_triggers()
  table.insert(package.loaders, lua_autoloader)

  total_setup_ms = (uv.hrtime() - started) / 1e6

  api.nvim_create_user_command("PackStatus", function()
    local stats = M.stats()
    vim.notify(
      ("vim.pack (Nix/NVF): %d/%d plugins loaded (initial setup %.2f ms)"):format(
        stats.loaded,
        stats.count,
        total_setup_ms
      ),
      vim.log.levels.INFO
    )
  end, { desc = "Show Nix-managed plugin status" })

  for _, cmd_name in ipairs({ "PackUpdate", "PackRestore", "PackClean" }) do
    api.nvim_create_user_command(cmd_name, function()
      vim.notify("Plugins are declaratively managed by Nix/NVF; rebuild flake to update.", vim.log.levels.INFO)
    end, { nargs = "*", bang = true, desc = "Nix-managed plugins notice" })
  end
end

function M.dir(name)
  return resolve_dir(name)
end

function M.is_loaded(name)
  local canonical = REPO_ALIASES[name] or (type(name) == "string" and name:match("([^/]+)$")) or name
  return loaded[canonical] == true
end

function M.list()
  return vim.deepcopy(order)
end

function M.stats()
  local loaded_count = 0
  for _, name in ipairs(order) do
    if loaded[name] then
      loaded_count = loaded_count + 1
    end
  end
  return { count = #order, loaded = loaded_count, setup_ms = total_setup_ms }
end

return M

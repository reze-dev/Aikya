local M = {}

local plugins = {}
local loaded = {}
local mounting = {}
local configured = {}
local configuring = {}
local active_count = 0
local total_count = 0
local setup_ms = 0
local ui_ready = false
local module_index = nil

local function normalize_src(raw)
  if raw:match("^%a[%w+.-]*://") or raw:sub(1, 1) == "/" then
    return raw
  end
  return "https://github.com/" .. raw .. ".git"
end

local function normalize_version(spec)
  if type(spec.branch) == "string" and spec.branch ~= "" then
    return spec.branch
  end
  local v = spec.version
  if v == nil then
    return nil
  end
  if type(v) == "string" then
    -- Treat semver constraints (*, ^9, 1.*, 1.3.0) as vim.VersionRange,
    -- while preserving branch/tag names such as "v3.0".
    if v:match("[%*%^~><=%s]") or v:match("^%d+%.%d+%.%d+$") then
      local ok, range = pcall(vim.version.range, v)
      if ok then
        return range
      end
    end
    return v
  end
  return v
end

local function derive_name(spec)
  if type(spec.name) == "string" and spec.name ~= "" then
    return spec.name
  end
  local src = spec.src or spec[1]
  return (src:gsub("%.git$", ""):match("[^/]+$") or src)
end

local function list_or_nil(val)
  if val == nil then
    return nil
  end
  return vim.islist(val) and val or { val }
end

local function merge_tables(dst, src, extend_paths, prefix)
  if type(src) ~= "table" then
    return src
  end
  dst = type(dst) == "table" and dst or {}
  for k, v in pairs(src) do
    local path = prefix ~= "" and (prefix .. "." .. tostring(k)) or tostring(k)
    if vim.islist(v) and extend_paths[path] and vim.islist(dst[k]) then
      vim.list_extend(dst[k], v)
    elseif type(v) == "table" and not vim.islist(v) and type(dst[k]) == "table" then
      dst[k] = merge_tables(dst[k], v, extend_paths, path)
    else
      dst[k] = v
    end
  end
  return dst
end

local function add_spec(raw, is_dep)
  if type(raw) == "string" then
    raw = { raw }
  end
  local src = normalize_src(raw.src or raw[1])
  local name = derive_name({ name = raw.name, src = src })
  local entry = plugins[name]
  local first = entry == nil
  if first then
    entry = {
      name = name,
      src = src,
      deps = {},
      events = {},
      fts = {},
      cmds = {},
      keys = {},
      opts_list = {},
      extend = {},
      lazy = is_dep and true or nil,
      priority = raw.priority or 50,
    }
    plugins[name] = entry
  end

  local ver = normalize_version(raw)
  if ver ~= nil then
    entry.version = ver
  end
  if raw.main then
    entry.main = raw.main
  end
  if raw.filetype_replay then
    entry.filetype_replay = list_or_nil(raw.filetype_replay)
  end
  if raw.build then
    entry.build = raw.build
  end
  if raw.priority and raw.priority > entry.priority then
    entry.priority = raw.priority
  end
  if not is_dep then
    if raw.lazy == false then
      entry.lazy = false
    elseif raw.lazy == true then
      if entry.lazy ~= false then
        entry.lazy = true
      end
    elseif raw.event ~= nil or raw.ft ~= nil or raw.cmd ~= nil or raw.keys ~= nil then
      if entry.lazy ~= false then
        entry.lazy = true
      end
    elseif entry.lazy == nil then
      entry.lazy = false
    end
  end
  if raw.init then
    entry.init = raw.init
  end
  if raw.config ~= nil then
    entry.config = raw.config
  end
  if raw.opts ~= nil then
    entry.opts_list[#entry.opts_list + 1] = raw.opts
  end
  if raw.opts_extend then
    for _, key in ipairs(list_or_nil(raw.opts_extend)) do
      entry.extend[key] = true
    end
  end

  for _, field in ipairs({
    { "event", entry.events },
    { "ft", entry.fts },
    { "cmd", entry.cmds },
    { "keys", entry.keys },
  }) do
    local items = list_or_nil(raw[field[1]])
    if items then
      vim.list_extend(field[2], items)
    end
  end

  if raw.dependencies then
    for _, dep in ipairs(list_or_nil(raw.dependencies)) do
      local dep_name = add_spec(dep, true)
      if not vim.tbl_contains(entry.deps, dep_name) then
        entry.deps[#entry.deps + 1] = dep_name
      end
    end
  end

  return name
end

local function resolve_opts(entry)
  if #entry.opts_list == 0 then
    return {}
  end
  local acc = {}
  for _, item in ipairs(entry.opts_list) do
    local resolved = type(item) == "function" and item(entry, acc) or item
    if type(resolved) == "table" then
      acc = merge_tables(acc, resolved, entry.extend, "")
    end
  end
  return acc
end

local function resolve_main(entry)
  if entry.main then
    return entry.main
  end
  local base = entry.name:gsub("%.nvim$", ""):gsub("%.lua$", "")
  local candidates = { base }
  local stripped = base:gsub("^nvim%-", "")
  if stripped ~= base then
    candidates[#candidates + 1] = stripped
  end
  for _, mod in ipairs(candidates) do
    if #vim.loader.find(mod) > 0 then
      return mod
    end
  end
  return base
end

local function report_failure(entry, stage, err)
  entry.failure = stage
  vim.notify(("Plugin %s failed during %s: %s"):format(entry.name, stage, tostring(err)), vim.log.levels.WARN)
end

local function run_config(entry)
  local opts = resolve_opts(entry)
  if type(entry.config) == "function" then
    entry.config(entry, opts)
  elseif entry.config == true or #entry.opts_list > 0 or entry.main then
    local mod = resolve_main(entry)
    local pkg = require(mod)
    assert(type(pkg) == "table" and type(pkg.setup) == "function", mod .. ".setup is unavailable")
    pkg.setup(opts)
  end
end

local function configure_entry(entry)
  local name = entry.name
  if configured[name] or configuring[name] then
    return true
  end
  if entry.failure or not loaded[name] then
    return false
  end
  configuring[name] = true
  for _, dep_name in ipairs(entry.deps) do
    if not configure_entry(plugins[dep_name]) then
      configuring[name] = nil
      report_failure(entry, "dependency setup", dep_name .. " is unavailable")
      return false
    end
  end
  local ok, err = xpcall(run_config, debug.traceback, entry)
  configuring[name] = nil
  if not ok then
    report_failure(entry, "setup", err)
    return false
  end
  configured[name] = true
  active_count = active_count + 1
  local notified, notify_err = pcall(vim.api.nvim_exec_autocmds, "User", {
    pattern = "PackLoad", data = name, modeline = false,
  })
  if not notified then
    vim.notify(("PackLoad callback failed for %s: %s"):format(name, notify_err), vim.log.levels.WARN)
  end
  return true
end

local function packadd_tree(name, visited)
  local entry = plugins[name]
  if not entry or entry.failure then
    return false
  end
  if loaded[name] or mounting[name] or visited[name] then
    return true
  end
  if not entry.installed then
    report_failure(entry, "installation", "checkout unavailable. Check the network and restart Neovim")
    return false
  end
  visited[name] = true
  for _, dep_name in ipairs(entry.deps) do
    if not packadd_tree(dep_name, visited) then
      report_failure(entry, "dependency loading", dep_name .. " is unavailable")
      return false
    end
  end

  if entry.stub_cmds then
    for _, cmd in ipairs(entry.stub_cmds) do
      pcall(vim.api.nvim_del_user_command, cmd)
    end
    entry.stub_cmds = nil
  end
  if entry.stub_groups then
    for _, group in ipairs(entry.stub_groups) do
      pcall(vim.api.nvim_del_augroup_by_id, group)
    end
    entry.stub_groups = nil
  end

  mounting[name] = true
  local ok, err = pcall(function()
    vim.cmd.packadd({ vim.fn.escape(name, " "), magic = { file = false } })
    if vim.v.vim_did_enter == 1 and entry.path and vim.uv.fs_stat(entry.path .. "/after/plugin") then
      local after_paths = vim.fn.glob(entry.path .. "/after/plugin/**/*.{vim,lua}", false, true)
      for _, path in ipairs(after_paths) do
        vim.cmd.source({ path, magic = { file = false } })
      end
    end
  end)
  mounting[name] = nil
  module_index = nil
  if not ok then
    report_failure(entry, "runtime loading", err)
    return false
  end
  loaded[name] = true
  return true
end

--- Load one or more managed plugins along with their dependency trees.
function M.load(names)
  local list = type(names) == "table" and names or { names }
  local pending = {}
  local visited = {}
  for _, name in ipairs(list) do
    if plugins[name] then
      packadd_tree(name, visited)
      pending[#pending + 1] = plugins[name]
    end
  end
  local ok = #pending == #list
  for _, entry in ipairs(pending) do
    if not configure_entry(entry) then
      ok = false
    end
  end
  return ok
end

local function replay_filetype(names, buffer)
  local groups = {}
  for _, name in ipairs(names) do
    if configured[name] then
      local replay = plugins[name].filetype_replay
      if not replay then
        vim.api.nvim_exec_autocmds("FileType", { buf = buffer, modeline = false })
        return
      end
      for _, group in ipairs(replay) do groups[group] = true end
    end
  end
  -- Replay only the new plugin's handlers and any native runtime groups it needs.
  for _, handler in ipairs(vim.api.nvim_get_autocmds({ event = "FileType" })) do
    if groups[handler.group_name] then
      groups[handler.group_name] = nil
      vim.api.nvim_exec_autocmds("FileType", { group = handler.group, buf = buffer, modeline = false })
    end
  end
end

local function register_event_triggers()
  local by_event = {}
  local very_lazy = {}

  for _, entry in pairs(plugins) do
    if not loaded[entry.name] and entry.lazy ~= false then
      for _, ev in ipairs(entry.events) do
        if ev == "VeryLazy" then
          very_lazy[#very_lazy + 1] = entry.name
        else
          local name, pat = ev:match("^(%S+)%s+(.+)$")
          name = name or ev
          local patterns = pat and vim.split(pat, ",", { plain = true, trimempty = true }) or { "*" }
          by_event[name] = by_event[name] or {}
          by_event[name][#by_event[name] + 1] = { plugin = entry.name, patterns = patterns }
        end
      end
      if #entry.fts > 0 then
        by_event.FileType = by_event.FileType or {}
        by_event.FileType[#by_event.FileType + 1] = { plugin = entry.name, patterns = entry.fts }
      end
    end
  end

  for event_name, specs in pairs(by_event) do
    local group = vim.api.nvim_create_augroup("PackEvent_" .. event_name, { clear = true })
    if event_name == "FileType" then
      local by_ft = {}
      for _, item in ipairs(specs) do
        for _, ft in ipairs(item.patterns) do
          by_ft[ft] = by_ft[ft] or {}
          by_ft[ft][#by_ft[ft] + 1] = item.plugin
        end
      end
      for ft, names in pairs(by_ft) do
        vim.api.nvim_create_autocmd("FileType", {
          group = group,
          pattern = ft,
          once = true,
          callback = function(ev)
            local to_load = {}
            for _, name in ipairs(names) do
              if not loaded[name] then
                to_load[#to_load + 1] = name
              end
            end
            if #to_load > 0 then
              M.load(to_load)
              replay_filetype(to_load, ev.buf)
            end
          end,
        })
      end
    else
      local by_pattern = {}
      for _, item in ipairs(specs) do
        for _, pattern in ipairs(item.patterns) do
          by_pattern[pattern] = by_pattern[pattern] or {}
          by_pattern[pattern][item.plugin] = true
        end
      end
      for pattern, names in pairs(by_pattern) do
        vim.api.nvim_create_autocmd(event_name, {
          group = group,
          pattern = pattern,
          once = true,
          callback = function(ev)
            local to_load = {}
            for name in pairs(names) do
              if not loaded[name] and not plugins[name].failure then
                to_load[#to_load + 1] = name
              end
            end
            if #to_load > 0 then
              M.load(to_load)
              if event_name == "BufReadPost" or event_name == "BufWritePre" then
                vim.api.nvim_exec_autocmds(event_name, {
                  buf = ev.buf and vim.api.nvim_buf_is_valid(ev.buf) and ev.buf or nil,
                  modeline = false,
                })
              end
            end
          end,
        })
      end
    end
  end

  local function run_very_lazy()
    if ui_ready then
      return
    end
    ui_ready = true
    if #very_lazy > 0 then
      M.load(very_lazy)
    end
    vim.api.nvim_exec_autocmds("User", { pattern = "VeryLazy", modeline = false })
  end

  local vgroup = vim.api.nvim_create_augroup("PackVeryLazy", { clear = true })
  vim.api.nvim_create_autocmd("UIEnter", {
    group = vgroup,
    once = true,
    callback = function()
      vim.defer_fn(run_very_lazy, 1)
    end,
  })
  vim.api.nvim_create_autocmd("VimEnter", {
    group = vgroup,
    once = true,
    callback = function()
      if #vim.api.nvim_list_uis() == 0 then
        vim.defer_fn(run_very_lazy, 1)
      end
    end,
  })
end

local function register_cmd_triggers()
  for _, entry in pairs(plugins) do
    if not loaded[entry.name] and #entry.cmds > 0 then
      entry.stub_cmds = entry.cmds
      for _, cmd in ipairs(entry.cmds) do
        vim.api.nvim_create_user_command(cmd, function(ev)
          if not M.load(entry.name) then return end
          vim.cmd({
            cmd = cmd,
            args = ev.fargs,
            bang = ev.bang,
            mods = ev.smods,
            range = ev.range > 0 and { ev.line1, ev.line2 } or nil,
            count = ev.count ~= -1 and ev.count or nil,
          })
        end, {
          nargs = "*",
          range = true,
          bang = true,
          complete = function(_, line, cursor)
            if not M.load(entry.name) then return {} end
            return vim.fn.getcompletion(line:sub(1, cursor), "cmdline")
          end,
        })
      end
    end
  end
end

local function replay_key_rhs(rhs)
  if type(rhs) == "function" then
    return rhs()
  end
  if type(rhs) == "string" then
    local cmd = rhs:match("^<[cC][mM][dD]>(.+)<[cC][rR]>$")
    if cmd then
      vim.cmd(cmd)
      return
    end
    local keys = vim.api.nvim_replace_termcodes(rhs, true, false, true)
    vim.api.nvim_feedkeys(keys, "m", false)
  end
end

local function register_key_triggers()
  for _, entry in pairs(plugins) do
    local is_loaded = loaded[entry.name]
    for _, key in ipairs(entry.keys) do
      if type(key) == "table" and key[1] then
        local lhs, rhs = key[1], key[2]
        local mode = key.mode or "n"
        local kopts = { desc = key.desc, silent = key.silent ~= false }
        if is_loaded then
          if type(rhs) == "function" or type(rhs) == "string" then
            vim.keymap.set(mode, lhs, rhs, kopts)
          end
        elseif type(rhs) == "function" then
          vim.keymap.set(mode, lhs, function()
            if M.load(entry.name) then return rhs() end
          end, kopts)
        elseif type(rhs) == "string" then
          vim.keymap.set(mode, lhs, function()
            if M.load(entry.name) then replay_key_rhs(rhs) end
          end, kopts)
        end
      end
    end
  end
end

local function build_module_index()
  local idx = {}
  for name, entry in pairs(plugins) do
    if not loaded[name] and entry.installed and entry.path then
      local lua_dir = entry.path .. "/lua"
      if vim.uv.fs_stat(lua_dir) then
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
  return idx
end

local function lua_autoloader(modname)
  local root = modname:match("^([^%.]+)")
  if not root then
    return nil
  end
  module_index = module_index or build_module_index()
  local plug = module_index[root]
  if not plug or loaded[plug] or mounting[plug] or plugins[plug].failure then
    return nil
  end
  if not M.load(plug) then return nil end
  local existing = package.loaded[modname]
  if existing ~= nil then
    return function()
      return existing
    end
  end
  for i = 2, 3 do
    local loader = package.loaders[i]
    if loader then
      local res = loader(modname)
      if type(res) == "function" then
        return res
      end
    end
  end
  return nil
end

local function register_build_hooks()
  vim.api.nvim_create_autocmd("PackChanged", {
    group = vim.api.nvim_create_augroup("CorePackBuildHooks", { clear = true }),
    callback = function(ev)
      local data = ev.data
      if not data or (data.kind ~= "install" and data.kind ~= "update") then
        return
      end
      local entry = plugins[data.spec.name]
      if not entry or not entry.build then
        return
      end
      vim.schedule(function()
        if not M.load(entry.name) then return end
        if type(entry.build) == "function" then
          local ok_fn, fn_err = pcall(entry.build, entry, data)
          if not ok_fn then
            vim.notify(("Build hook failed for %s: %s"):format(entry.name, tostring(fn_err)), vim.log.levels.WARN)
          end
        elseif type(entry.build) == "string" and vim.startswith(entry.build, ":") then
          local ok_cmd, cmd_err = pcall(vim.cmd, entry.build:sub(2))
          if not ok_cmd then
            vim.notify(("Build command %s failed for %s: %s"):format(entry.build, entry.name, tostring(cmd_err)), vim.log.levels.WARN)
          end
        end
      end)
    end,
  })
end

local function register_commands()
  vim.api.nvim_create_user_command("PackUpdate", function(ev)
    vim.cmd.packupdate({ args = ev.fargs, bang = ev.bang, mods = ev.smods })
  end, {
    nargs = "*", bang = true, desc = "Update vim.pack plugins",
    complete = function(_, line, cursor)
      local native_line = line:sub(1, cursor):gsub("%f[%w]PackUpdate%f[%W]", "packupdate", 1)
      return vim.fn.getcompletion(native_line, "cmdline")
    end,
  })

  vim.api.nvim_create_user_command("PackRestore", function()
    vim.pack.update(nil, { target = "lockfile" })
  end, { desc = "Restore vim.pack plugins to nvim-pack-lock.json" })

  vim.api.nvim_create_user_command("PackClean", function(ev)
    local inactive = {}
    for _, p in ipairs(vim.pack.get(nil, { info = false })) do
      if not p.active then
        inactive[#inactive + 1] = p.spec.name
      end
    end
    if #inactive == 0 then
      vim.notify("No inactive plugins to remove", vim.log.levels.INFO)
      return
    end
    vim.pack.del(inactive, { force = ev.bang })
  end, { bang = true, desc = "Delete inactive vim.pack plugins" })

  vim.api.nvim_create_user_command("PackStatus", function()
    local lines = {
      string.format("vim.pack: %d/%d plugins loaded (initial setup %.2f ms)", active_count, total_count, setup_ms),
    }
    local names = vim.tbl_keys(plugins)
    table.sort(names)
    for _, name in ipairs(names) do
      local entry = plugins[name]
      local state = entry.failure and ("failed (" .. entry.failure .. ")")
        or (configured[name] and "loaded" or (entry.installed and "deferred" or "missing"))
      lines[#lines + 1] = string.format("  %-30s %s", name, state)
    end
    vim.notify(table.concat(lines, "\n"), vim.log.levels.INFO)
  end, { desc = "Show vim.pack plugin status" })
end

--- Register plugin specs, provision via vim.pack, and bind native lazy triggers.
function M.setup(raw_specs)
  local started = vim.uv.hrtime()
  for _, raw in ipairs(raw_specs) do
    add_spec(raw, false)
  end

  local pack_specs = {}
  local names = vim.tbl_keys(plugins)
  table.sort(names)
  total_count = #names
  for _, name in ipairs(names) do
    local entry = plugins[name]
    pack_specs[#pack_specs + 1] = {
      src = entry.src,
      name = entry.name,
      version = entry.version,
    }
  end

  register_build_hooks()

  local ok, err = pcall(vim.pack.add, pack_specs, {
    confirm = false,
    load = function(plug_data)
      local entry = plugins[plug_data.spec.name]
      if entry then
        entry.path = plug_data.path
        entry.dir = plug_data.path
        entry.installed = true
      end
    end,
  })
  if not ok then
    vim.notify("vim.pack setup warning: " .. tostring(err), vim.log.levels.WARN)
  end

  local sorted = vim.tbl_values(plugins)
  table.sort(sorted, function(a, b)
    if a.priority ~= b.priority then
      return a.priority > b.priority
    end
    return a.name < b.name
  end)

  for _, entry in ipairs(sorted) do
    if type(entry.init) == "function" then
      local initialized, init_err = xpcall(entry.init, debug.traceback, entry)
      if not initialized then report_failure(entry, "init", init_err) end
    end
  end

  local eager = {}
  for _, entry in ipairs(sorted) do
    if entry.lazy == false then
      eager[#eager + 1] = entry.name
    end
  end
  if #eager > 0 then
    M.load(eager)
  end

  register_event_triggers()
  register_cmd_triggers()
  register_key_triggers()
  table.insert(package.loaders, lua_autoloader)
  register_commands()
  setup_ms = (vim.uv.hrtime() - started) / 1e6
end

function M.dir(name)
  return plugins[name] and plugins[name].path or nil
end

function M.is_loaded(name)
  return configured[name] == true
end

function M.list()
  return plugins
end

function M.stats()
  return {
    count = total_count,
    loaded = active_count,
    startuptime = setup_ms,
  }
end

return M

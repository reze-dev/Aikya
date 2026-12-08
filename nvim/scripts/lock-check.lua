local function check()
  assert(vim.fn.has("nvim-0.13") == 1, "Neovim 0.13 or later is required")
  assert(not package.loaded.lazy and vim.fn.exists(":Lazy") == 0, "Lazy.nvim is active")
  local pack = require("core.pack")
  local lock = vim.json.decode(table.concat(vim.fn.readfile(vim.go.packlockfile), "\n")).plugins or {}
  local specs = pack.list()
  local native = {}
  for _, plugin in ipairs(vim.pack.get(nil, { info = false })) do
    native[plugin.spec.name] = plugin
  end
  local changed = {}
  for name, spec in pairs(specs) do
    local entry = lock[name]
    assert(name ~= "lazy.nvim" and not spec.src:lower():find("/folke/lazy.nvim", 1, true), "Lazy.nvim is declared")
    local plugin = assert(native[name], name .. " is missing from vim.pack")
    assert(spec.path == plugin.path and spec.src == plugin.spec.src, name .. " differs from its vim.pack registration")
    local result = spec.path and vim.system({ "git", "-C", spec.path, "rev-parse", "HEAD" }, { text = true }):wait()
    if not entry or not result or result.code ~= 0 or vim.trim(result.stdout) ~= entry.rev then
      changed[#changed + 1] = name
    end
    lock[name] = nil
  end
  for name in pairs(lock) do
    changed[#changed + 1] = name .. " (unused pin)"
  end
  table.sort(changed)
  assert(#changed == 0, "Plugin checkout differs from lockfile: " .. table.concat(changed, ", "))
  print(("Verified %d native vim.pack registrations and pinned checkouts"):format(vim.tbl_count(specs)))
end

local ok, err = xpcall(check, debug.traceback)
if not ok then
  io.stderr:write(err .. "\n")
  vim.cmd("cquit 1")
end

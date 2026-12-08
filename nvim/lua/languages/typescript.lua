local M = {}

local toolchain = require("core.toolchain")
local probes = {}

local function project_root(file)
  local workspace = vim.fs.root(file, toolchain.NODE_WORKSPACE_MARKERS)
  local git = require("core.project").git_root(file)
  if git and (not workspace or #git > #workspace) then workspace = git end
  local root = workspace or vim.fs.root(file, { "tsconfig.json", "jsconfig.json", "package.json" })
  local deno = vim.fs.root(file, { "deno.json", "deno.jsonc" })
  local deno_lock = vim.fs.root(file, "deno.lock")
  if (deno and (not root or #deno >= #root)) or (deno_lock and (not root or #deno_lock > #root)) then
    return
  end
  return root or vim.fs.dirname(file)
end

local function supports_native_lsp(root, callback)
  local executable = toolchain.node_executable(root, "tsc")
  local stat = executable and vim.uv.fs_stat(executable)
  if not stat then
    callback(false)
    return
  end

  local stamp = { stat.dev, stat.ino, stat.mtime.sec, stat.mtime.nsec, stat.size }
  local probe = probes[executable]
  if probe and vim.deep_equal(probe.stamp, stamp) then
    if probe.waiting then
      probe.waiting[#probe.waiting + 1] = callback
    else
      callback(probe.supports_lsp)
    end
    return
  end

  probe = { stamp = stamp, waiting = { callback } }
  probes[executable] = probe
  local function finish(supported)
    local waiting = probe.waiting
    probe.waiting = nil
    probe.supports_lsp = supported
    for _, ready in ipairs(waiting) do
      ready(supported)
    end
  end

  -- A project may use Node to run tsc. Keep that version check off the UI thread.
  local started = pcall(vim.system, { executable, "--version" }, { text = true, timeout = 2000 }, function(result)
    vim.schedule(function()
      local version = vim.version.parse(result.stdout or "")
      finish(result.code == 0 and version ~= nil and version.major >= 7)
    end)
  end)
  if not started then finish(false) end
end

function M.setup()
  -- Use the same monorepo and Deno root rules for both servers.
  local function root_for(native)
    return function(buf, ready)
      local file = vim.api.nvim_buf_get_name(buf)
      if file == "" then return end
      local root = project_root(file)
      if not root then return end
      local filetype = vim.bo[buf].filetype
      supports_native_lsp(root, function(supported)
        if supported == native and vim.api.nvim_buf_is_loaded(buf)
          and vim.api.nvim_buf_get_name(buf) == file and vim.bo[buf].filetype == filetype then
          ready(root)
        end
      end)
    end
  end
  vim.lsp.config("tsc", { root_dir = root_for(true) })
  vim.lsp.config("ts_ls", { root_dir = root_for(false) })
end

return M

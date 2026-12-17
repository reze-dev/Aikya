local M = {}

M.MASON_BIN = vim.fn.stdpath("data") .. "/mason/bin"
M.PRIMARY_MARKER = vim.fn.stdpath("data") .. "/mason/.primary-bootstrapped"

-- Single source of truth for Mason-managed external binaries. Each entry is
-- { mason_package_name, optional_executable_name }.
M.PRIMARY_TOOLS = {
  python = {
    servers = { "basedpyright" },
    packages = {
      { "basedpyright", "basedpyright-langserver" },
      { "ruff" },
      { "debugpy", "debugpy-adapter" },
    },
  },
  go = {
    servers = { "gopls" },
    packages = {
      { "gopls" },
      { "delve", "dlv" },
      { "gofumpt" },
      { "goimports" },
      { "goimports-reviser" },
      { "golangci-lint" },
      { "gomodifytags" },
      { "impl" },
      { "iferr" },
    },
  },
  rust = {
    servers = {},
    packages = {
      { "rust-analyzer" },
      { "codelldb" },
    },
  },
  c = {
    servers = { "clangd" },
    packages = {
      { "clangd" },
      { "clang-format" },
      { "codelldb" },
    },
  },
  lua = {
    servers = { "lua_ls" },
    packages = {
      { "lua-language-server" },
      { "stylua" },
    },
  },
}

M.FT_ALIAS = {
  gomod = "go",
  gowork = "go",
  gotmpl = "go",
  cpp = "c",
  objc = "c",
  objcpp = "c",
  cuda = "c",
}

M.SECONDARY_PACKAGES = {
  { "typescript-language-server" },
  { "html-lsp", "vscode-html-language-server" },
  { "css-lsp", "vscode-css-language-server" },
  { "json-lsp", "vscode-json-language-server" },
  { "yaml-language-server" },
  { "dockerfile-language-server", "docker-langserver" },
  { "docker-compose-language-service", "docker-compose-langserver" },
  { "zls" },
  { "bash-language-server" },
  { "shellcheck" },
  { "shfmt" },
  { "taplo" },
  { "nixfmt" },
  { "prettier" },
  { "marksman" },
  { "yamllint" },
  { "hadolint" },
  { "tflint" },
  { "terraform" },
  { "terraform-ls" },
}

-- Node servers can be installed in a workspace even when absent from PATH.
M.NODE_LANGUAGE_SERVERS = {
  ansiblels = { "ansible-language-server", "--stdio" },
  bashls = { "bash-language-server", "start" },
  cssls = { "vscode-css-language-server", "--stdio" },
  docker_compose_language_service = { "docker-compose-langserver", "--stdio" },
  html = { "vscode-html-language-server", "--stdio" },
  jsonls = { "vscode-json-language-server", "--stdio" },
  ts_ls = { "typescript-language-server", "--stdio" },
  tsc = { "tsc", "--lsp", "--stdio" },
  yamlls = { "yaml-language-server", "--stdio" },
}

M.NODE_WORKSPACE_MARKERS = {
  "package-lock.json", "yarn.lock", "pnpm-lock.yaml", "pnpm-workspace.yaml", "bun.lock", "bun.lockb",
}

-- Executable mapping for secondary servers that use PATH.
M.SECONDARY_SERVER_BINS = {
  cmake = "cmake-language-server",
  dockerls = "docker-langserver",
  groovyls = "groovy-language-server",
  helm_ls = "helm_ls",
  lemminx = "lemminx",
  marksman = "marksman",
  nil_ls = "nil",
  taplo = "taplo",
  terraformls = "terraform-ls",
  zls = "zls",
}

local installing = {}
local failed = {}
local warned = {}

function M.ensure_mason_path()
  if not vim.uv.fs_stat(M.MASON_BIN) then
    return
  end
  local parts = vim.split(vim.env.PATH or "", ":", { plain = true, trimempty = true })
  for _, p in ipairs(parts) do
    if p == M.MASON_BIN then
      return
    end
  end
  parts[#parts + 1] = M.MASON_BIN
  vim.env.PATH = table.concat(parts, ":")
end

function M.has_exe(bin)
  if vim.fn.executable(bin) == 1 then
    return true
  end
  return vim.fn.executable(M.MASON_BIN .. "/" .. bin) == 1
end

local function find_mise_install(mise_root, bin)
  if not mise_root or mise_root == "" then
    return nil
  end
  local tool_dir = vim.fs.joinpath(mise_root, "installs", bin)
  local stat = vim.uv.fs_stat(tool_dir)
  if not stat or stat.type ~= "directory" then
    return nil
  end
  local function check_version_dir(vdir)
    for _, candidate in ipairs({
      vim.fs.joinpath(vdir, bin),
      vim.fs.joinpath(vdir, "bin", bin),
    }) do
      if vim.fn.executable(candidate) == 1 then
        return candidate
      end
    end
  end
  local latest = check_version_dir(vim.fs.joinpath(tool_dir, "latest"))
  if latest then
    return latest
  end
  local versions = {}
  for name, ftype in vim.fs.dir(tool_dir) do
    if ftype == "directory" or ftype == "link" then
      versions[#versions + 1] = name
    end
  end
  table.sort(versions, function(a, b) return a > b end)
  for _, ver in ipairs(versions) do
    local found = check_version_dir(vim.fs.joinpath(tool_dir, ver))
    if found then
      return found
    end
  end
end

--- Resolve an executable path, unwrapping mise shims directly to installed
--- binaries to avoid shim startup latency and isolated XDG_DATA_HOME re-installs.
function M.resolve_bin(bin)
  if type(bin) ~= "string" or bin == "" then
    return bin
  end
  local path = vim.fn.exepath(bin)
  if path == "" then
    local mason = vim.fs.joinpath(M.MASON_BIN, bin)
    if vim.fn.executable(mason) == 1 then
      return mason
    end
    return bin
  end
  local mise_root, shim_name = path:match("^(.-)/shims/([^/]+)$")
  if mise_root and shim_name == bin then
    local direct = find_mise_install(mise_root, bin)
      or find_mise_install(vim.env.MISE_DATA_DIR, bin)
      or (vim.env.HOME and find_mise_install(vim.fs.joinpath(vim.env.HOME, ".local", "share", "mise"), bin))
    if direct then
      return direct
    end
  end
  return path
end

function M.node_executable(root, name)
  if root then
    local path = vim.fs.joinpath(root, "node_modules", ".bin", name)
    if vim.fn.executable(path) == 1 then return path end

    local boundary = require("core.project").git_root(root) or vim.fs.root(root, M.NODE_WORKSPACE_MARKERS)
    if boundary and boundary ~= root then
      for directory in vim.fs.parents(root) do
        path = vim.fs.joinpath(directory, "node_modules", ".bin", name)
        if vim.fn.executable(path) == 1 then return path end
        if directory == boundary then break end
      end
    end
  end
  local path = vim.fn.exepath(name)
  return path ~= "" and path or nil
end

function M.is_immutable_env()
  return vim.uv.fs_stat("/etc/NIXOS") ~= nil
end

function M.can_auto_install(force)
  if force then
    return true
  end
  if vim.env.NVIM_SKIP_MASON_INSTALL == "1" or M.is_immutable_env() then
    return false
  end
  return #vim.api.nvim_list_uis() > 0
end

local PRIMARY_ORDER = { "python", "go", "rust", "c", "lua" }

local function primary_specs()
  local packages, servers = {}, {}
  for _, key in ipairs(PRIMARY_ORDER) do
    local spec = M.PRIMARY_TOOLS[key]
    vim.list_extend(packages, spec.packages)
    vim.list_extend(servers, spec.servers)
  end
  return packages, servers
end

--- Build the deduplicated ensure_installed specification list for mason-tool-installer.
function M.mason_ensure_installed()
  local merged = {}
  local seen = {}
  local function append_list(items)
    for _, pkg in ipairs(items) do
      if not seen[pkg[1]] then
        seen[pkg[1]] = true
        local cmd = pkg[2] or pkg[1]
        merged[#merged + 1] = {
          pkg[1],
          condition = function()
            local path = vim.fn.exepath(cmd)
            return path == "" or vim.fs.relpath(M.MASON_BIN, path) ~= nil
          end,
        }
      end
    end
  end
  append_list((primary_specs()))
  append_list(M.SECONDARY_PACKAGES)
  return merged
end

function M.missing_packages(items)
  local missing = {}
  local seen = {}
  for _, item in ipairs(items) do
    local name = item[1]
    local exe = item[2] or name
    if not seen[name] and not M.has_exe(exe) then
      seen[name] = true
      missing[#missing + 1] = item
    end
  end
  return missing
end

function M.hot_attach(servers)
  M.ensure_mason_path()
  if not require("core.pack").is_loaded("nvim-lspconfig") then
    return
  end
  local enable = {}
  local seen = {}
  for _, srv in ipairs(servers or {}) do
    if not seen[srv] then
      seen[srv] = true
      enable[#enable + 1] = srv
    end
  end
  -- Also enable any secondary server whose executable just appeared.
  for srv, bin in pairs(M.SECONDARY_SERVER_BINS) do
    if not seen[srv] and M.has_exe(bin) then
      seen[srv] = true
      enable[#enable + 1] = srv
    end
  end
  if #enable > 0 then
    require("core.lsp").enable(enable)
  end
end

local function write_primary_marker()
  local dir = vim.fn.fnamemodify(M.PRIMARY_MARKER, ":h")
  if not vim.uv.fs_stat(dir) then
    vim.fn.mkdir(dir, "p")
  end
  pcall(vim.fn.writefile, { tostring(os.time()) }, M.PRIMARY_MARKER)
end

--- Install missing Mason packages asynchronously and hot-attach matching LSP servers.
function M.install_missing(packages, opts)
  opts = opts or {}
  local to_install = {}
  local names = {}
  for _, item in ipairs(M.missing_packages(packages)) do
    local name = item[1]
    if not installing[name] and not failed[name] then
      installing[name] = true
      to_install[#to_install + 1] = name
      names[#names + 1] = name
    end
  end
  if #to_install == 0 then
    if opts.on_complete then
      opts.on_complete(true)
    end
    return
  end
  if not M.can_auto_install(opts.force) then
    for _, name in ipairs(to_install) do
      installing[name] = nil
    end
    if opts.label and not warned[opts.label] then
      warned[opts.label] = true
      vim.notify(
        ("Missing %s tools (%s). Run :MasonToolsInstall or install onto PATH."):format(opts.label, table.concat(names, ", ")),
        vim.log.levels.WARN
      )
    end
    if opts.on_complete then
      opts.on_complete(false)
    end
    return
  end

  require("core.pack").load({ "mason.nvim" })
  local mr = require("mason-registry")
  vim.notify("Mason: installing " .. table.concat(names, ", ") .. "...", vim.log.levels.INFO)

  mr.refresh(function(ok)
    if not ok then
      for _, name in ipairs(to_install) do
        installing[name] = nil
        failed[name] = true
      end
      vim.schedule(function()
        vim.notify("Mason registry refresh failed; check connectivity or run :MasonUpdate", vim.log.levels.WARN)
        if opts.on_complete then
          opts.on_complete(false)
        end
      end)
      return
    end

    local remaining = #to_install
    local all_ok = true
    local installed_now = {}

    local function finish_one(name, success)
      installing[name] = nil
      if success then
        installed_now[#installed_now + 1] = name
      else
        failed[name] = true
        all_ok = false
      end
      remaining = remaining - 1
      if remaining == 0 then
        vim.schedule(function()
          M.ensure_mason_path()
          if #installed_now > 0 then
            vim.notify("Mason installed: " .. table.concat(installed_now, ", "), vim.log.levels.INFO)
            M.hot_attach(opts.servers)
            if not vim.uv.fs_stat(M.PRIMARY_MARKER) then
              local all_primary = primary_specs()
              if #M.missing_packages(all_primary) == 0 then
                write_primary_marker()
              end
            end
          end
          if opts.on_complete then
            opts.on_complete(all_ok)
          end
        end)
      end
    end

    for _, name in ipairs(to_install) do
      local has_pkg, pkg = pcall(mr.get_package, name)
      if not has_pkg or not pkg then
        finish_one(name, false)
      elseif pkg:is_installed() then
        finish_one(name, true)
      else
        pkg:install({}, function(success, result)
          if not success then
            vim.schedule(function()
              vim.notify(("Mason failed installing %s: %s"):format(name, tostring(result)), vim.log.levels.WARN)
            end)
          end
          finish_one(name, success)
        end)
      end
    end
  end)
end

--- Ensure primary ecosystems (Go, Python, Rust, C/C++, Lua) are provisioned once
--- on clean interactive installs without adding overhead to subsequent warm boots.
function M.bootstrap_primary()
  if vim.uv.fs_stat(M.PRIMARY_MARKER) then
    return
  end
  local all, servers = primary_specs()
  local missing = M.missing_packages(all)
  if #missing == 0 then
    write_primary_marker()
    return
  end
  if not M.can_auto_install(false) then
    return
  end
  M.install_missing(missing, {
    servers = servers,
    on_complete = function(ok)
      if ok and #M.missing_packages(all) == 0 then
        write_primary_marker()
      end
    end,
  })
end

--- Check and provision missing Mason tools when opening a primary filetype.
function M.ensure_for_filetype(ft)
  local key = M.FT_ALIAS[ft] or ft
  local spec = M.PRIMARY_TOOLS[key]
  if not spec then
    return
  end
  local missing = M.missing_packages(spec.packages)
  if #missing == 0 then
    return
  end
  M.install_missing(missing, {
    label = key,
    servers = spec.servers,
  })
end

return M

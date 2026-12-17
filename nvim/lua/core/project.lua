local M = {}

local markers = {
  "Cargo.toml", "go.mod", "go.work", "pyproject.toml", "uv.lock", "requirements.txt",
  "build.zig", "build.zig.zon", "CMakeLists.txt", "meson.build",
  "Makefile", "makefile", "GNUmakefile", "build.ninja",
}

function M.marker_names()
  return vim.list_extend({ ".nvim-tasks.json" }, markers)
end
local preferred = {
  rust = "Cargo.toml", go = "go.mod", gomod = "go.mod", gowork = "go.work",
  python = "pyproject.toml", zig = "build.zig",
  c = "CMakeLists.txt", cpp = "CMakeLists.txt", cmake = "CMakeLists.txt",
}

local ignored_exts = {
  o = true, a = true, so = true, dylib = true, dll = true,
  d = true, rlib = true, rmeta = true, pdb = true,
  txt = true, log = true, cmake = true, json = true,
  ninja = true, lock = true, c = true, cpp = true, cc = true,
  h = true, hpp = true, rs = true, go = true, zig = true,
  sh = true, bash = true, zsh = true, lua = true, py = true,
  pl = true, rb = true, js = true, ts = true, md = true,
}

function M.git_root(path)
  local root = vim.fs.root(path, ".git")
  while root do
    local marker = vim.fs.joinpath(root, ".git")
    local stat = vim.uv.fs_stat(marker)
    if stat and (stat.type == "file" or vim.uv.fs_stat(vim.fs.joinpath(marker, "HEAD"))) then
      return root
    end
    local parent = vim.fs.dirname(root)
    if not parent or parent == root then
      break
    end
    root = vim.fs.root(parent, ".git")
  end
end

function M.recent_roots()
  local roots, seen_roots, seen_dirs = {}, {}, {}
  local project_markers = M.marker_names()
  local function add(file, from_history)
    if vim.fn.isabsolutepath(file) ~= 1 then return end
    local directory = vim.fs.dirname(vim.fs.normalize(file))
    if seen_dirs[directory] or (from_history and not vim.uv.fs_stat(file)) then return end
    seen_dirs[directory] = true
    local root = M.git_root(directory) or vim.fs.root(directory, project_markers)
    if root and not seen_roots[root] then
      seen_roots[root] = true
      roots[#roots + 1] = root
    end
  end

  local buffers = vim.fn.getbufinfo({ buflisted = 1 })
  table.sort(buffers, function(a, b) return a.lastused > b.lastused end)
  for _, buffer in ipairs(buffers) do
    if vim.bo[buffer.bufnr].buftype == "" then add(buffer.name, false) end
  end
  for _, file in ipairs(vim.v.oldfiles) do add(file, true) end
  return roots
end

-- Prefer the nearest manifest. Filetype breaks ties in mixed-language projects.
function M.resolve()
  local file = vim.api.nvim_buf_get_name(0)
  local oil = vim.bo.filetype == "oil" and package.loaded.oil
  local terminal = vim.bo.buftype == "terminal" and vim.b.snacks_terminal
  local directory = (oil and oil.get_current_dir()) or (terminal and terminal.cwd)
  local dir = directory or (vim.bo.buftype == "" and file ~= "" and vim.fs.dirname(file)) or vim.fn.getcwd()
  if vim.bo.filetype == "python" and file ~= "" then
    return require("languages.python").root(file), "python"
  end
  local git_root = M.git_root(dir)
  local best = preferred[vim.bo.filetype]
  local current = dir
  while current do
    if best and vim.uv.fs_stat(vim.fs.joinpath(current, best)) then
      return current, best
    end
    for _, name in ipairs(markers) do
      if vim.uv.fs_stat(vim.fs.joinpath(current, name)) then
        return current, name
      end
    end
    local parent = vim.fs.dirname(current)
    if current == git_root or parent == current then break end
    current = parent
  end

  local workspace
  local clients = package.loaded["vim.lsp"] and vim.lsp.get_clients({ bufnr = 0 }) or {}
  for _, client in ipairs(clients) do
    local root = client.config.root_dir
    if type(root) == "string" and vim.fs.relpath(root, dir) and (not workspace or #root > #workspace) then
      workspace = root
    end
  end
  return workspace or git_root or vim.fs.root(dir, ".nvim-tasks.json") or dir
end

function M.root()
  local root, manifest = M.resolve()
  if manifest == "Cargo.toml" and package.loaded["vim.lsp"] then
    for _, client in ipairs(vim.lsp.get_clients({ bufnr = 0, name = "rust-analyzer" })) do
      if client.root_dir and vim.fs.relpath(client.root_dir, root) then
        return client.root_dir
      end
    end
  end
  return root
end

local configured_trees = {}

function M.set_cmake_dir(root, directory)
  configured_trees[root] = directory
end

function M.cmake_dir(root)
  if vim.b.cmake_build_dir then
    local path = vim.b.cmake_build_dir
    return vim.fn.isabsolutepath(path) == 1 and path or vim.fs.joinpath(root, path)
  end
  local boundary = M.git_root(root)
  local source = root
  while source do
    if vim.uv.fs_stat(source .. "/CMakeLists.txt") then
      local configured = configured_trees[source]
      if configured and vim.uv.fs_stat(vim.fs.joinpath(configured, "CMakeCache.txt")) then
        return configured
      end
      local database = vim.uv.fs_realpath(vim.fs.joinpath(source, "compile_commands.json"))
      if database then
        local tree = vim.fs.dirname(database)
        if vim.uv.fs_stat(vim.fs.joinpath(tree, "CMakeCache.txt")) then return tree end
      end
      for _, name in ipairs({ "build", "build/debug", "build/release", "out/debug", "out/release", "cmake-build-debug", "cmake-build-release", "." }) do
        local path = vim.fs.joinpath(source, name)
        if vim.uv.fs_stat(path .. "/CMakeCache.txt") then
          return path
        end
      end
    end
    if source == boundary or source == vim.fs.dirname(source) then break end
    source = vim.fs.dirname(source)
  end
end

function M.cmake_presets(root)
  local configure, build = {}, {}
  local visited = {}
  local function collect(list, presets)
    if not vim.islist(presets) then return end
    for _, preset in ipairs(presets) do
      if type(preset) == "table" and type(preset.name) == "string" and not preset.hidden
        and preset.condition ~= false and not vim.tbl_contains(list, preset.name) then
        list[#list + 1] = preset.name
      end
    end
  end
  local function visit(path)
    local stat = vim.uv.fs_stat(path)
    if not stat or stat.type ~= "file" then return end
    local key = vim.uv.fs_realpath(path) or vim.fs.normalize(path)
    if visited[key] then return end
    visited[key] = true
    local ok, data = pcall(function()
      return vim.json.decode(table.concat(vim.fn.readfile(path), "\n"))
    end)
    if not ok or type(data) ~= "table" then return end
    collect(configure, data.configurePresets)
    collect(build, data.buildPresets)
    if vim.islist(data.include) then
      for _, include in ipairs(data.include) do
        if type(include) == "string" and include ~= "" then
          visit(vim.fn.isabsolutepath(include) == 1 and include or vim.fs.joinpath(vim.fs.dirname(path), include))
        end
      end
    end
  end
  visit(vim.fs.joinpath(root, "CMakePresets.json"))
  visit(vim.fs.joinpath(root, "CMakeUserPresets.json"))
  return configure, build
end

function M.find_executables(root)
  root = root or M.root()
  local candidates = {}
  local seen = {}

  local search_dirs = {
    "target/debug",
    "target/release",
    "zig-out/bin",
    "build",
    "build/bin",
    "build/debug",
    "build/release",
    "out",
    "out/debug",
    "out/release",
    "bin",
    "cmake-build-debug",
    "cmake-build-release",
  }

  local cmake_build = M.cmake_dir(root)
  if cmake_build then
    table.insert(search_dirs, 1, cmake_build)
  end
  if vim.b.cmake_build_dir then
    table.insert(search_dirs, 1, vim.b.cmake_build_dir)
  end
  local cargo_target = vim.env.CARGO_TARGET_DIR
  if cargo_target and cargo_target ~= "" then
    table.insert(search_dirs, vim.fs.joinpath(cargo_target, "debug"))
    table.insert(search_dirs, vim.fs.joinpath(cargo_target, "release"))
  end

  local ignored_dirs = { CMakeFiles = true, Testing = true, _deps = true, deps = true, incremental = true }
  local scanned = {}
  local function scan(dir, depth)
    dir = vim.fs.normalize(dir)
    if (scanned[dir] or 0) >= depth then
      return
    end
    local stat = vim.uv.fs_stat(dir)
    if not stat or stat.type ~= "directory" then
      return
    end
    scanned[dir] = depth
    for name, ftype in vim.fs.dir(dir, {
      depth = depth,
      skip = function(path)
        local leaf = vim.fs.basename(path)
        return not vim.startswith(leaf, ".") and not ignored_dirs[leaf]
      end,
    }) do
      if not vim.startswith(vim.fs.basename(name), ".") and ftype ~= "directory" then
        local file = vim.fs.joinpath(dir, name)
        if vim.fn.isdirectory(file) == 0 and vim.fn.executable(file) == 1 then
          local ext = vim.fn.fnamemodify(file, ":e"):lower()
          if not ignored_exts[ext] and not seen[file] then
            seen[file] = true
            candidates[#candidates + 1] = file
          end
        end
      end
    end
  end

  for _, dir in ipairs(search_dirs) do
    local full_dir = vim.fn.isabsolutepath(dir) == 1 and dir or vim.fs.joinpath(root, dir)
    local depth = cmake_build and vim.fs.normalize(full_dir) ~= root and 3 or 1
    scan(full_dir, depth)
  end
  scan(root, 1)

  table.sort(candidates)
  return candidates
end

return M

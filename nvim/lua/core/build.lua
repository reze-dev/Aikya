local M = {}

local running = {}
local statuses = {}
local active_titles = {}
local use_process_groups = vim.fn.has("unix") == 1

local commands = {
  ["Cargo.toml"] = { "cargo", "build", "--message-format=short" },
  ["build.zig"] = { "zig", "build" },
  ["Makefile"] = { "make" },
  ["makefile"] = { "make" },
  ["GNUmakefile"] = { "make" },
  ["build.ninja"] = { "ninja" },
}

local function notify_lualine()
  local lualine = package.loaded.lualine
  if lualine then
    lualine.refresh({ place = { "statusline" } })
  end
end

local function refresh_buffer_status(bufnr)
  local name = vim.api.nvim_buf_get_name(bufnr)
  if vim.bo[bufnr].buftype ~= "" or name == "" then
    return
  end
  local status
  for root in pairs(statuses) do
    if vim.fs.relpath(root, name) then
      local project_root = vim.api.nvim_buf_call(bufnr, require("core.project").resolve)
      status = statuses[project_root]
      break
    end
  end
  vim.b[bufnr].ide_build_status = status
end

local function update_project_buffers(project_root, status)
  statuses[project_root] = status
  for _, bufnr in ipairs(vim.api.nvim_list_bufs()) do
    if vim.api.nvim_buf_is_loaded(bufnr) then
      local name = vim.api.nvim_buf_get_name(bufnr)
      if name ~= "" and vim.fs.relpath(project_root, name) then
        refresh_buffer_status(bufnr)
      end
    end
  end
  notify_lualine()
end

vim.api.nvim_create_autocmd({ "BufReadPost", "BufNewFile", "BufFilePost" }, {
  group = vim.api.nvim_create_augroup("IdeBuildStatus", { clear = true }),
  callback = function(event) refresh_buffer_status(event.buf) end,
})

function M.status(bufnr)
  return vim.b[bufnr or vim.api.nvim_get_current_buf()].ide_build_status
end

local function terraform_items(directory, stdout)
  local ok, report = pcall(vim.json.decode, stdout or "")
  if not ok or type(report) ~= "table" or type(report.valid) ~= "boolean" or not vim.islist(report.diagnostics) then
    return
  end
  local items = {}
  for _, diagnostic in ipairs(report.diagnostics) do
    if type(diagnostic) ~= "table" then return end
    local range = diagnostic.range
    local filename = type(range) == "table" and range.filename or nil
    local start = filename and range.start
    local text = diagnostic.summary or "Terraform validation"
    if diagnostic.detail and diagnostic.detail ~= "" then
      text = text .. " " .. diagnostic.detail:gsub("%s+", " ")
    end
    items[#items + 1] = {
      filename = filename and (vim.fn.isabsolutepath(filename) == 1 and filename or vim.fs.joinpath(directory, filename)),
      lnum = start and start.line,
      col = start and start.column,
      type = diagnostic.severity == "warning" and "W" or "E",
      text = text,
    }
  end
  if report.valid then
    items[#items + 1] = { text = "Success! The configuration is valid." }
  end
  return items
end

local function finish(id, directory, title, tab, result, canceled, parse_output)
  -- Give errorformat the build directory so relative compiler paths resolve
  -- correctly even if the user switched windows before the process finished.
  local lines = { "Build directory: " .. directory }
  for _, stream in ipairs({ result.stdout or "", result.stderr or "" }) do
    vim.list_extend(lines, vim.split(stream, "\n", { plain = true, trimempty = true }))
  end
  if result.signal and result.signal ~= 0 and not canceled then
    lines[#lines + 1] = ("Build process terminated by signal %d"):format(result.signal)
  end
  local ok = result.code == 0 and result.signal == 0
  local status = canceled and "canceled" or ok and "succeeded" or "failed"
  if vim.fn.getqflist({ id = id }).id == id then
    local items = parse_output and parse_output(directory, result.stdout)
    vim.fn.setqflist({}, "r", {
      id = id,
      title = title .. " (" .. status .. ")",
      items = items,
      lines = not items and lines or nil,
      efm = "%-DBuild directory: %f,%f:%l:%c: %m,%f:%l: %m," .. vim.o.errorformat,
    })
    if not ok and not canceled and vim.api.nvim_get_current_tabpage() == tab and vim.fn.getqflist({ id = 0 }).id == id then
      vim.cmd.copen()
    end
  end
  vim.notify(title .. " " .. status, (ok or canceled) and vim.log.levels.INFO or vim.log.levels.ERROR)
end

local function expose_cmake_database(root, directory)
  local database = vim.fs.joinpath(directory, "compile_commands.json")
  local link = vim.fs.joinpath(root, "compile_commands.json")
  if not vim.uv.fs_stat(database) or vim.uv.fs_lstat(link)
      or vim.uv.fs_stat(vim.fs.joinpath(root, "compile_flags.txt"))
      or vim.uv.fs_stat(vim.fs.joinpath(root, "build", "compile_commands.json")) then
    return
  end
  local ok, err = vim.uv.fs_symlink(vim.fs.relpath(root, database) or database, link)
  if not ok and not vim.uv.fs_lstat(link) then
    vim.notify("Could not expose CMake compilation database: " .. tostring(err), vim.log.levels.WARN)
  end
end

local function has_compilation_input(root)
  for _, path in ipairs({ "compile_commands.json", "compile_flags.txt", "build/compile_commands.json" }) do
    if vim.fn.filereadable(vim.fs.joinpath(root, path)) == 1 then return true end
  end
  return false
end

local function refresh_cmake_database(root, directory, had_compilation_input)
  expose_cmake_database(root, directory)
  -- clangd caches missing databases, so a first configure needs to refresh open files.
  if not had_compilation_input and has_compilation_input(root) then
    require("core.lsp").restart_clangd(root)
  end
end

if use_process_groups then
  vim.api.nvim_create_autocmd("VimLeavePre", {
    group = vim.api.nvim_create_augroup("IdeBuildShutdown", { clear = true }),
    callback = function()
      for _, build in pairs(running) do
        vim.uv.kill(-build.process.pid, build.canceled and "sigkill" or "sigterm")
      end
    end,
  })
end

local function start(cmd, root, project_root, opts)
  opts = opts or {}
  local next_step = opts.next_step
  local on_success = opts.on_success
  if running[project_root] then
    vim.notify("Build already running in " .. (active_titles[project_root] or root), vim.log.levels.WARN)
    return
  end
  local title = table.concat(cmd, " ")
  if next_step then
    title = title .. " → " .. table.concat(next_step.cmd, " ")
  end
  title = title .. " · " .. root
  vim.fn.setqflist({}, " ", { title = title .. " (running)" })
  local id = vim.fn.getqflist({ id = 0 }).id
  local tab = opts.tab or vim.api.nvim_get_current_tabpage()
  local buf = opts.buf or vim.api.nvim_get_current_buf()
  local function update_origin(status)
    if vim.api.nvim_buf_is_valid(buf) then
      local name = vim.api.nvim_buf_get_name(buf)
      if name == "" or vim.bo[buf].buftype ~= "" then
        vim.b[buf].ide_build_status = status
      end
    end
  end
  active_titles[project_root] = title
  update_origin("BUILD")
  update_project_buffers(project_root, "BUILD")

  local launch
  local function on_exit(directory, result)
    local build = running[project_root]
    local canceled = build and build.canceled
    local succeeded = not canceled and result.code == 0 and result.signal == 0
    if succeeded and on_success then
      local callback = on_success
      on_success = nil
      callback(result)
    end
    if next_step and succeeded then
      local step = next_step
      next_step = nil
      launch(step.cmd, step.cwd)
      return
    end
    running[project_root] = nil
    active_titles[project_root] = nil
    local status = canceled and "BUILD CANCELED"
      or (result.code == 0 and result.signal == 0) and "BUILD OK"
      or "BUILD FAILED"
    update_origin(status)
    update_project_buffers(project_root, status)
    finish(id, directory, title, tab, result, canceled, opts.parse_output)
  end

  launch = function(command, directory)
    local resolved = require("core.toolchain").resolve_bin(command[1])
    if vim.fn.executable(resolved) == 0 then
      on_exit(directory, { code = 1, signal = 0, stderr = "Build tool missing from PATH: " .. command[1] })
      return
    end
    local argv = vim.list_extend({ resolved }, vim.list_slice(command, 2))
    local ok, process = pcall(vim.system, argv, {
      cwd = directory, text = true, detach = use_process_groups, env = opts.env or { NO_COLOR = "1" },
    }, vim.schedule_wrap(function(result) on_exit(directory, result) end))
    if ok then
      running[project_root] = { process = process }
    else
      on_exit(directory, { code = 1, stderr = tostring(process) })
    end
  end
  launch(cmd, root)
end

local function read_tasks(root)
  local path = vim.fs.joinpath(root, ".nvim-tasks.json")
  local lstat = vim.uv.fs_lstat(path)
  if not lstat or lstat.type ~= "file" or vim.fn.filereadable(path) == 0 then
    return nil, path
  end
  local ok, tasks = pcall(function()
    return vim.json.decode(table.concat(vim.fn.readfile(path), "\n"))
  end)
  if not ok or type(tasks) ~= "table" or vim.islist(tasks) then
    return nil, path
  end
  return tasks, path
end

local function cmake_configure_cmd(build_type, preset, directory)
  if preset then
    return { "cmake", "--preset", preset }
  end
  local cmd = { "cmake", "-S", ".", "-B", directory or "build", "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON", "-DCMAKE_BUILD_TYPE=" .. build_type }
  if vim.fn.executable("ninja") == 1 then
    vim.list_extend(cmd, { "-G", "Ninja" })
  end
  return cmd
end

local python_tasks = { "build", "lint", "sync", "test" }
local build_tasks = {
  ["go.mod"] = { "coverage", "lint", "test", "vet" },
  ["go.work"] = { "coverage", "lint", "test", "vet" },
  ["Cargo.toml"] = { "check", "clippy", "debug", "release", "test" },
  ["build.zig"] = { "debug", "release", "test" },
  ["CMakeLists.txt"] = { "configure", "debug", "preset", "release", "test" },
  ["python"] = python_tasks,
  ["pyproject.toml"] = python_tasks,
  ["uv.lock"] = python_tasks,
  ["requirements.txt"] = python_tasks,
}

function M.complete(lead, line, cursor)
  local project = require("core.project")
  local root, manifest = project.resolve()
  local previous = line:sub(1, cursor - #lead):match("%f[%w]Build%s+(.-)%s*$")
  local candidates = {}
  if previous == "" then
    candidates = vim.deepcopy(build_tasks[manifest] or {})
    if vim.bo.filetype == "terraform" then
      candidates[#candidates + 1] = "validate"
    end
  elseif manifest == "CMakeLists.txt" and (previous == "configure" or previous == "preset") then
    local configure, build = project.cmake_presets(root)
    candidates = previous == "configure" and configure or build
  end
  return vim.tbl_filter(function(candidate) return vim.startswith(candidate, lead) end, candidates)
end

function M.run(args)
  local project = require("core.project")
  local root, manifest = project.resolve()
  local task, profile = args[1], args[2]
  local command = commands[manifest]
  local cwd = root

  local accepts_targets = command and (command[1] == "make" or command[1] == "ninja")
  if task == "validate" and (vim.bo.filetype == "terraform" or not accepts_targets) then
    local file = vim.api.nvim_buf_get_name(0)
    if vim.bo.filetype ~= "terraform" or file == "" then
      vim.notify("Open a Terraform source file before validating a module", vim.log.levels.WARN)
      return
    end
    cwd = vim.fs.dirname(file)
    start({ "terraform", "validate", "-json" }, cwd, root, { parse_output = terraform_items })
    return
  elseif manifest == "go.mod" or manifest == "go.work" then
    local go = require("languages.go")
    if task == "coverage" then
      local file = vim.api.nvim_buf_get_name(0)
      if vim.bo.filetype ~= "go" or file == "" then
        vim.notify("Open a Go source file before running package coverage", vim.log.levels.WARN)
        return
      end
      cwd = vim.fs.dirname(file)
      command = go.command(cwd, "test", { "-cover", "." })
    elseif task == "test" then
      command = go.command(root, "test", { manifest == "go.work" and "all" or "./..." })
    elseif task == "vet" then
      command = go.command(root, "vet", { manifest == "go.work" and "all" or "./..." })
    elseif task == "lint" then
      command = { "golangci-lint", "run" }
    else
      command = go.command(root, "build", { manifest == "go.work" and "all" or "./..." })
    end
  elseif manifest == "Cargo.toml" then
    local first_option = 2
    if task == "check" or task == "clippy" or task == "test" then
      command = { "cargo", task, "--message-format=short" }
    elseif task == "release" then
      command = { "cargo", "build", "--release", "--message-format=short" }
    elseif task == "debug" then
      command = { "cargo", "build", "--message-format=short" }
    elseif task and vim.startswith(task, "-") then
      first_option = 1
    elseif task then
      command = nil
    end
    if command and args[first_option] then
      command = vim.list_extend(vim.deepcopy(command), args, first_option)
    end
  elseif manifest == "build.zig" then
    if task == "release" then
      command = { "zig", "build", "-Doptimize=ReleaseSafe" }
    elseif task == "test" then
      command = { "zig", "build", "test" }
    elseif task == "debug" then
      command = { "zig", "build" }
    elseif task then
      command = nil
    end
  elseif manifest == "python" or manifest == "pyproject.toml" or manifest == "uv.lock" or manifest == "requirements.txt" then
    local python = require("languages.python")
    if not task or task == "test" then
      if vim.fn.executable("uv") == 1 and (vim.uv.fs_stat(vim.fs.joinpath(root, "uv.lock")) or vim.uv.fs_stat(vim.fs.joinpath(root, "pyproject.toml"))) then
        command = { "uv", "run", "--no-sync", "pytest" }
      else
        command = { python.tool(root, "pytest") }
      end
    elseif task == "lint" then
      command = { python.tool(root, "ruff"), "check", "." }
    elseif task == "sync" then
      command = { "uv", "sync" }
    elseif task == "build" then
      command = { "uv", "build" }
    else
      command = nil
    end
  elseif manifest == "CMakeLists.txt" then
    local had_compilation_input = has_compilation_input(root)
    if task == "configure" then
      local dir = vim.b.cmake_build_dir and project.cmake_dir(root) or vim.fs.joinpath(root, "build")
      start(cmake_configure_cmd("Debug", profile, dir), root, root, {
        -- A preset or existing cache can override this environment default.
        env = { NO_COLOR = "1", CMAKE_EXPORT_COMPILE_COMMANDS = vim.env.CMAKE_EXPORT_COMPILE_COMMANDS or "ON" },
        on_success = function(result)
          -- Let CMake expand binaryDir, including inherited presets and environment macros.
          local configured = dir
          if profile then
            configured = (result.stdout or ""):match("%-%- Build files have been written to: ([^\r\n]+)[\r\n]*$")
          end
          if configured and vim.uv.fs_stat(vim.fs.joinpath(configured, "CMakeCache.txt")) then
            project.set_cmake_dir(root, configured)
            refresh_cmake_database(root, configured, had_compilation_input)
          end
        end,
      })
      return
    elseif task == "debug" or task == "release" then
      local btype = task == "release" and "Release" or "Debug"
      local dir = vim.b.cmake_build_dir and project.cmake_dir(root) or vim.fs.joinpath(root, "build", task)
      local build = { "cmake", "--build", ".", "--config", btype }
      if vim.uv.fs_stat(dir .. "/CMakeCache.txt") then
        refresh_cmake_database(root, dir, had_compilation_input)
        cwd = dir
        command = build
      else
        start(cmake_configure_cmd(btype, nil, dir), root, root, {
          on_success = function() refresh_cmake_database(root, dir, had_compilation_input) end,
          next_step = { cmd = build, cwd = dir },
        })
        return
      end
    elseif task == "preset" then
      if not profile then
        local _, build_presets = project.cmake_presets(root)
        if #build_presets == 0 then
          vim.notify("No build presets found for " .. root, vim.log.levels.WARN)
          return
        end
        local origin = { tab = vim.api.nvim_get_current_tabpage(), buf = vim.api.nvim_get_current_buf() }
        vim.ui.select(build_presets, { prompt = "CMake build preset:" }, function(choice)
          if choice then
            start({ "cmake", "--build", "--preset", choice }, root, root, origin)
          end
        end)
        return
      end
      command = { "cmake", "--build", "--preset", profile }
    elseif task == "test" then
      cwd = project.cmake_dir(root)
      if not cwd or not vim.uv.fs_stat(cwd .. "/CMakeCache.txt") then
        vim.notify("Run :Build configure or set b:cmake_build_dir to an existing build tree.", vim.log.levels.WARN)
        return
      end
      command = { "ctest", "--test-dir", ".", "--output-on-failure" }
    elseif not task then
      cwd = project.cmake_dir(root)
      if not cwd or not vim.uv.fs_stat(cwd .. "/CMakeCache.txt") then
        vim.notify("Run :Build configure or set b:cmake_build_dir to an existing build tree.", vim.log.levels.WARN)
        return
      end
      command = { "cmake", "--build", "." }
    else
      command = nil
    end
  elseif accepts_targets then
    command = vim.list_extend(vim.deepcopy(command), args)
  elseif task then
    command = nil
  end

  if not command then
    vim.notify("No build command for this project and task", vim.log.levels.WARN)
    return
  end
  start(command, cwd, root)
end

local function project_tasks(root)
  local tasks, path = read_tasks(root)
  if not tasks then
    vim.notify("No valid project task file at " .. path, vim.log.levels.WARN)
  end
  return tasks, path
end

local function valid_command(command)
  return type(command) == "table" and vim.islist(command) and #command > 0
    and type(command[1]) == "string" and command[1] ~= ""
    and vim.iter(command):all(function(arg) return type(arg) == "string" end)
end

local function run_task(name, command, root, path, origin)
  if not valid_command(command) then
    vim.notify("Expected an argv array for task '" .. name .. "' in " .. path, vim.log.levels.ERROR)
    return
  end
  start(command, root, root, origin)
end

function M.task(name)
  local root = require("core.project").resolve()
  local tasks, path = project_tasks(root)
  if tasks then
    run_task(name, tasks[name], root, path)
  end
end

function M.complete_tasks(arg_lead)
  local root = require("core.project").resolve()
  local tasks = read_tasks(root)
  if not tasks then
    return {}
  end
  local names = {}
  for k in pairs(tasks) do
    if arg_lead == "" or vim.startswith(k, arg_lead) then
      names[#names + 1] = k
    end
  end
  table.sort(names)
  return names
end

function M.pick_task()
  local root = require("core.project").resolve()
  local tasks, path = project_tasks(root)
  if not tasks then
    return
  end
  local names = vim.tbl_keys(tasks)
  table.sort(names)
  if #names == 0 then
    vim.notify("No tasks defined in " .. path, vim.log.levels.WARN)
    return
  end
  local origin = { tab = vim.api.nvim_get_current_tabpage(), buf = vim.api.nvim_get_current_buf() }
  vim.ui.select(names, {
    prompt = "Run task:",
    format_item = function(name)
      local cmd = tasks[name]
      return valid_command(cmd) and (name .. "  (" .. table.concat(cmd, " ") .. ")") or name
    end,
  }, function(choice)
    if choice then
      run_task(choice, tasks[choice], root, path, origin)
    end
  end)
end

function M.stop()
  local root = require("core.project").resolve()
  local build = running[root]
  if not build then
    vim.notify("No build is running for this project", vim.log.levels.INFO)
    return
  end
  if build.canceled then
    return
  end
  local process = build.process
  if use_process_groups then
    -- Make, Ninja and shell tasks can leave children holding the output pipes.
    local ok, err = vim.uv.kill(-process.pid, "sigterm")
    if not ok then
      vim.notify("Could not stop build in " .. root .. ": " .. tostring(err), vim.log.levels.WARN)
      return
    end
    -- Give the group time to clean up, then stop processes that ignored SIGTERM.
    vim.defer_fn(function()
      if running[root] == build then
        vim.uv.kill(-process.pid, "sigkill")
      end
    end, 1000)
  elseif not process:is_closing() then
    process:kill(15)
  else
    return
  end
  build.canceled = true
end

return M

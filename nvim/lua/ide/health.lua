local M = {}

function M.check()
  local health = vim.health
  local toolchain = require("core.toolchain")
  toolchain.ensure_mason_path()

  health.start("Neovim IDE")
  if vim.fn.has("nvim-0.13") == 1 then
    health.ok("Neovim " .. tostring(vim.version()) .. " (vim.pack native)")
  else
    health.error("Neovim 0.13 nightly is required", { "See README.md for setup." })
  end

  local pack = package.loaded["core.pack"] and require("core.pack").stats()
  if pack then
    health.info(string.format("vim.pack managed plugins: %d/%d currently loaded", pack.loaded, pack.count))
  end

  local mason_pkgs = vim.fn.stdpath("data") .. "/mason/packages"
  if vim.uv.fs_stat(mason_pkgs) then
    local installed = 0
    for _, ftype in vim.fs.dir(mason_pkgs) do
      if ftype == "directory" then
        installed = installed + 1
      end
    end
    health.ok(string.format("Mason tool directory active (%d packages) → %s", installed, toolchain.MASON_BIN))
  else
    health.info("Mason packages directory not populated yet; primary tools auto-install interactively or via :MasonToolsInstall")
  end

  local blink_dir = package.loaded["core.pack"] and require("core.pack").dir("blink.cmp")
  if blink_dir then
    local library = vim.iter({ "libblink_cmp_fuzzy.so", "libblink_cmp_fuzzy.dylib", "libblink_cmp_fuzzy.dll" }):find(function(name)
      return vim.fn.filereadable(vim.fs.joinpath(blink_dir, "target/release", name)) == 1
    end)
    if library then
      health.ok("blink.cmp Rust fuzzy library present → " .. vim.fs.joinpath(blink_dir, "target/release", library))
    else
      health.info("blink.cmp Rust fuzzy library missing; Blink can use the Lua matcher if provisioning fails")
    end
  end

  local theme = require("core.theme")
  local active = theme.read_base46_theme() or theme.DEFAULT_THEME
  local cache_file = theme.cache_dir .. "/" .. active .. ".luac"
  if vim.uv.fs_stat(cache_file) then
    health.ok("Base46 compiled theme cache active (" .. active .. ") → " .. cache_file)
  else
    health.info("Base46 theme cache not compiled yet (" .. active .. "); run :Base46Compile")
  end

  local tools = {
    ["Navigation"] = { "git", "rg", "fd" },
    ["Go"] = { "go", "gopls", "gofmt", "gofumpt", "goimports", "goimports-reviser", "dlv", "golangci-lint", "gomodifytags", "iferr", "impl" },
    ["Python"] = { "python3", "uv", "basedpyright-langserver", "ruff", "debugpy-adapter" },
    ["Rust"] = { "cargo", "rust-analyzer", "rustfmt", "codelldb" },
    ["C/C++"] = { "clangd", "clang-format", "clang-tidy", "cmake", "ninja", "make", "gdb", "codelldb" },
    ["Infrastructure"] = {
      "yaml-language-server", "helm_ls", "ansible-language-server",
      "terraform-ls", "nil", "shellcheck", "shfmt", "fish", "fish_indent", "taplo", "sqlfluff",
    },
  }
  local preferred = {
    git = true, go = true, gopls = true, gofmt = true, dlv = true,
    python3 = true, ["basedpyright-langserver"] = true,
    cargo = true, ["rust-analyzer"] = true, rustfmt = true,
    clangd = true, ["clang-format"] = true,
  }
  for name, executables in vim.spairs(tools) do
    health.start(name)
    for _, exe in ipairs(executables) do
      local path = vim.fn.exepath(exe)
      if path ~= "" then
        health.ok(exe .. " → " .. path)
      elseif preferred[exe] then
        health.warn(exe .. " is missing from PATH", { "See docs/dependencies.md for system and Mason installation options." })
      else
        health.info(exe .. " unavailable (optional or alternative tool)")
      end
    end
  end

  health.start("Project Python")
  local python = require("languages.python")
  -- :checkhealth switches to its report buffer before calling this check.
  local function source_file(buf)
    if buf <= 0 or vim.bo[buf].buftype ~= "" then return end
    local name = vim.api.nvim_buf_get_name(buf)
    if name ~= "" and not name:match("^%w[%w+.-]*://") then return name end
  end
  local previous_tab = vim.fn.tabpagenr("#")
  local previous_window = vim.fn.winnr("#")
  local file = source_file(vim.api.nvim_get_current_buf())
    or (previous_window > 0 and source_file(vim.fn.winbufnr(previous_window)))
    or (previous_tab > 0 and source_file(vim.fn.tabpagebuflist(previous_tab)[vim.fn.tabpagewinnr(previous_tab)] or -1))
  local root = python.root(file)
  local interpreter = python.interpreter(root)
  if interpreter then
    health.info("Interpreter for " .. root .. " → " .. interpreter)
  else
    health.warn("No Python interpreter found for " .. root)
  end
  local ruff = python.tool(root, "ruff")
  if vim.fn.executable(ruff) == 1 then
    health.ok("Ruff for " .. root .. " → " .. ruff)
  else
    health.info("Ruff unavailable for " .. root)
  end

  local adapter = vim.fn.exepath("debugpy-adapter")
  if adapter ~= "" then
    health.ok("Python launch adapter → " .. adapter)
  elseif python.has_debugpy(interpreter) then
    health.ok("Python launch adapter → " .. interpreter .. " -m debugpy.adapter")
  elseif vim.fn.executable("uv") == 1 then
    health.info("Python launch can fall back to uv to provide debugpy")
  else
    health.info("Python launch adapter unavailable; install debugpy in the project or through Mason")
  end

  if file and vim.filetype.match({ filename = file }) == "sql" then
    health.start("Project SQL")
    local sql = require("languages.sql")
    local command = sql.command(file)
    if vim.fn.executable(command) == 1 then
      health.ok("SQLFluff for " .. sql.root(file) .. " → " .. command)
    else
      health.info("SQLFluff unavailable for " .. sql.root(file) .. "; see docs/dependencies.md")
    end
  end
end

return M

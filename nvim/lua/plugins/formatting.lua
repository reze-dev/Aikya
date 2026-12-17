local function manual_format()
  local started = require("conform").format({ async = true, lsp_format = "fallback" })
  if not started then
    vim.notify("No formatter available for this buffer. See :ConformInfo for details", vim.log.levels.WARN)
  end
end

local function format_on_save(event)
  local buf = event.buf
  local ft = vim.bo[buf].filetype
  if ft == "gitcommit" or ft == "gitrebase" or ft == "markdown" or ft == "markdown.mdx" then
    return
  end
  if not require("core.format").autoformat_enabled(buf) then
    return
  end
  local pack = require("core.pack")
  if pack.is_loaded("conform.nvim") or pack.load("conform.nvim") then
    require("conform").format({ bufnr = buf, async = false, timeout_ms = 1500, lsp_format = "fallback" })
  end
end

return {
  -- ─── Conform — Authoritative Formatter ───────────────────────
  {
    "stevearc/conform.nvim",
    cmd = { "ConformInfo", "Format" },
    keys = {
      { "<leader>uf", "<cmd>FormatToggleBuf<cr>", desc = "Toggle format on save for buffer" },
      {
        "<leader>cf",
        manual_format,
        mode = { "n", "x" },
        desc = "Format buffer/selection",
      },
    },
    opts = {
      notify_no_formatters = false,
      formatters_by_ft = {
        c = { "clang-format" },
        cpp = { "clang-format" },
        rust = { "rustfmt" },
        go = function()
          local imports = vim.fn.executable("goimports-reviser") == 1 and "goimports-reviser" or "goimports"
          local fmt = vim.fn.executable("gofumpt") == 1 and "gofumpt" or "gofmt"
          return { imports, fmt }
        end,
        zig = { "zigfmt" },
        lua = { "stylua" },
        python = { "ruff_organize_imports", "ruff_format" },
        toml = { "taplo" },
        javascript = { "prettier" },
        typescript = { "prettier" },
        javascriptreact = { "prettier" },
        typescriptreact = { "prettier" },
        html = { "prettier" },
        css = { "prettier" },
        scss = { "prettier" },
        json = { "prettier" },
        jsonc = { "prettier" },
        yaml = { "prettier" },
        ["yaml.docker-compose"] = { "prettier" },
        ["yaml.helm-values"] = { "prettier" },
        terraform = { "terraform_fmt" },
        ["terraform-vars"] = { "terraform_fmt" },
        markdown = { "prettier" },
        ["markdown.mdx"] = { "prettier" },
        graphql = { "prettier" },
        nix = { "nixfmt", "alejandra", stop_after_first = true },
        fish = { "fish_indent" },
        sh = { "shfmt" },
        bash = { "shfmt" },
        sql = { "sqlfluff" },
      },
    },
    config = function(_, opts)
      require("core.toolchain").ensure_mason_path()
      local conform = require("conform")
      local function python_ruff(_, ctx)
        local root = require("languages.python").root(ctx.filename)
        return require("languages.python").tool(root, "ruff")
      end
      opts.formatters = vim.tbl_deep_extend("force", opts.formatters or {}, {
        prettier = {
          prepend_args = function(_, ctx)
            local args = {}
            local git = require("core.project").git_root(ctx.dirname)
            local stop = git and vim.fs.dirname(git)
            for _, name in ipairs({ ".gitignore", ".prettierignore" }) do
              local file = vim.fs.find(name, { path = ctx.dirname, upward = true, stop = stop, type = "file" })[1]
              if file then
                vim.list_extend(args, { "--ignore-path", file })
              end
            end
            return args
          end,
        },
        ruff_format = { command = python_ruff },
        ruff_organize_imports = { command = python_ruff },
        terraform_fmt = {
          command = function()
            return require("core.toolchain").resolve_bin("terraform")
          end,
        },
        zigfmt = {
          command = function()
            return require("core.toolchain").resolve_bin("zig")
          end,
        },
        sqlfluff = {
          command = function(_, ctx) return require("languages.sql").command(ctx.filename) end,
          cwd = function(_, ctx) return require("languages.sql").root(ctx.filename) end,
          args = function(_, ctx)
            return vim.list_extend({ "fix" }, require("languages.sql").stdin_args(ctx.filename))
          end,
        },
      })
      conform.setup(opts)
      vim.api.nvim_create_user_command("Format", manual_format, { desc = "Format the current buffer" })
    end,
    init = function()
      vim.api.nvim_create_autocmd("BufWritePre", {
        group = vim.api.nvim_create_augroup("Autoformat", { clear = true }),
        desc = "Format on save",
        callback = format_on_save,
      })
      vim.api.nvim_create_user_command("FormatToggle", function()
        vim.g.disable_autoformat = not vim.g.disable_autoformat
        vim.notify("Autoformat " .. (vim.g.disable_autoformat and "disabled" or "enabled"), vim.log.levels.INFO)
      end, { desc = "Toggle autoformat on save" })

      vim.api.nvim_create_user_command("FormatToggleBuf", function()
        vim.b.disable_autoformat = not vim.b.disable_autoformat
        vim.notify("Autoformat (buffer) " .. (vim.b.disable_autoformat and "disabled" or "enabled"), vim.log.levels.INFO)
      end, { desc = "Toggle autoformat on save (buffer)" })
    end,
  },

  -- ─── nvim-lint — Supplemental Linting ────────────────────────
  {
    "mfussenegger/nvim-lint",
    event = { "BufReadPre", "BufNewFile", "BufWritePost", "InsertLeave" },
    cmd = "Lint",
    keys = {
      { "<leader>cl", "<cmd>Lint<cr>", desc = "Lint current buffer" },
    },
    opts = {
      -- c/cpp intentionally omitted: clangd --clang-tidy owns C/C++ analysis.
      linters_by_ft = {
        sh = { "shellcheck" },
        bash = { "shellcheck" },
        fish = { "fish" },
        python = { "ruff" },
        go = { "golangcilint" },
        yaml = { "yamllint" },
        ["yaml.docker-compose"] = { "yamllint" },
        dockerfile = { "hadolint" },
        terraform = { "tflint" },
        ["terraform-vars"] = { "tflint" },
        sql = { "sqlfluff" },
      },
    },
    config = function(_, opts)
      require("core.toolchain").ensure_mason_path()
      local lint = require("lint")
      lint.linters_by_ft = opts.linters_by_ft
      local executables = { fish = "fish", golangcilint = "golangci-lint" }
      if lint.linters.ruff then
        lint.linters.ruff.cmd = function()
          local file = vim.api.nvim_buf_get_name(0)
          local python = require("languages.python")
          return python.tool(python.root(file ~= "" and file or vim.fn.getcwd()), "ruff")
        end
      end

      local shellcheck = lint.linters.shellcheck
      shellcheck.args = {
        "--format", "json1",
        function()
          local file = vim.api.nvim_buf_get_name(0)
          if not vim.bo.modified and vim.fn.filereadable(file) == 1 then
            return file
          end
          return "-"
        end,
      }

      local fish = lint.linters.fish
      -- Fish reports line numbers for a named script, and /dev/stdin needs a pipe it can reopen.
      fish.cmd = "sh"
      fish.args = { "-c", 'cat | "$1" --no-config --no-execute /dev/stdin', "fish-lint",
        function() return vim.fn.exepath("fish") end }
      fish.stdin = true
      fish.parser = require("lint.parser").from_errorformat(
        "%E/dev/stdin (line %l): %m,%Z%p^%.%#,%-C%.%#", { source = "fish" })

      local sqlfluff = lint.linters.sqlfluff
      local parse_sqlfluff = sqlfluff.parser
      sqlfluff.cmd = function()
        return require("languages.sql").command(vim.api.nvim_buf_get_name(0))
      end
      sqlfluff.stream = "both"
      sqlfluff.parser = function(output, buf)
        -- SQLFluff can write an ignore warning to stderr alongside its JSON results.
        local json = output:match("^%s*(%[[^\r\n]*%])")
        if json then return parse_sqlfluff(json, buf) end
        local message = output:match("User Error:%s*([^\r\n]+)")
        if not message and output:find("KeyError: 'Unknown dialect'", 1, true) then
          message = "Unknown SQLFluff dialect. Check the project settings in .sqlfluff or pyproject.toml."
        end
        if not message then return parse_sqlfluff(output, buf) end
        return { { lnum = 0, col = 0, severity = vim.diagnostic.severity.ERROR,
          source = "sqlfluff", code = "config", message = message } }
      end

      local lint_augroup = vim.api.nvim_create_augroup("NvimLint", { clear = true })
      local save_only = { tflint = true }
      local manual_only = { golangcilint = true }

      local function configure_linter(linter)
        local file = vim.fs.normalize(vim.api.nvim_buf_get_name(0))
        if linter.name == "yamllint" then
          local config = file ~= "" and vim.fs.find({ ".yamllint", ".yamllint.yaml", ".yamllint.yml" }, {
            path = vim.fs.dirname(file),
            upward = true,
            type = "file",
          })[1]
          if config then
            table.insert(linter.args, 1, "--config-file=" .. config)
          end
        elseif linter.name == "golangcilint" and file ~= "" then
          if not linter.args then
            package.loaded["lint.linters.golangcilint"] = nil
            local fresh = lint.linters.golangcilint
            if type(fresh) == "table" and fresh.args then
              linter = vim.deepcopy(fresh)
              linter.name = "golangcilint"
            end
          end
          linter.cwd = vim.fs.dirname(file)
          if linter.args then
            if type(linter.args[#linter.args]) == "function" then
              linter.args[#linter.args] = vim.fs.root(file, { "go.mod", "go.work" }) and "." or file
            end
            if linter.args[1] == "run" and not vim.tbl_contains(linter.args, "--allow-parallel-runners") then
              table.insert(linter.args, 2, "--allow-parallel-runners")
            end
            local flag = require("languages.go").build_flag(linter.cwd)
            if flag then
              local tags = flag:sub(#"-tags=" + 1):gsub("%s+", ",")
              table.insert(linter.args, 2, "--build-tags=" .. tags)
            end
          end
        elseif linter.name == "sqlfluff" then
          local sql = require("languages.sql")
          linter.cwd = sql.root(file)
          linter.args = vim.list_extend({ "lint", "--format=json" }, sql.stdin_args(file))
        elseif linter.name == "tflint" and file ~= "" then
          local cwd = vim.fn.getcwd()
          local directory = vim.fs.dirname(file)
          linter.args = { "--format=json", "--chdir=" .. directory }
          local config_root = vim.fs.root(directory, ".tflint.hcl")
          if config_root then
            table.insert(linter.args, "--config=" .. vim.fs.joinpath(config_root, ".tflint.hcl"))
          end
          linter.parser = function(output)
            local ok, report = pcall(vim.json.decode, output)
            local diagnostics = {}
            if not ok or type(report) ~= "table" or not vim.islist(report.issues) then return diagnostics end
            local severity = vim.diagnostic.severity
            local severities = { error = severity.ERROR, warning = severity.WARN, notice = severity.INFO }
            for _, issue in ipairs(report.issues) do
              local range = issue.range
              local path = range.filename
              if vim.fn.isabsolutepath(path) == 0 then
                path = vim.fs.joinpath(cwd, path)
              end
              if vim.fs.normalize(path) == file then
                diagnostics[#diagnostics + 1] = {
                  lnum = range.start.line - 1,
                  col = range.start.column - 1,
                  end_lnum = range["end"].line - 1,
                  end_col = range["end"].column - 1,
                  severity = severities[issue.rule.severity],
                  source = "tflint",
                  code = issue.rule.name,
                  message = issue.message,
                }
              end
            end
            return diagnostics
          end
        end
        return linter
      end

      local function run_lint(event)
        local bufnr = vim.api.nvim_get_current_buf()
        if vim.bo[bufnr].buftype ~= "" or (event and vim.b[bufnr].bigfile) then
          return
        end
        local ft = vim.bo[bufnr].filetype
        if not ft or ft == "" then
          return
        end
        local linters = lint.linters_by_ft[ft] or {}
        if type(linters) ~= "table" or #linters == 0 then
          return
        end

        require("core.toolchain").ensure_mason_path()

        local valid_linters = {}
        for _, name in ipairs(linters) do
          local executable = executables[name]
          local enabled = not event
            or (not manual_only[name] and (event == "BufWritePost" or not save_only[name]))
          if name == "tflint" and vim.fn.filereadable(vim.api.nvim_buf_get_name(bufnr)) == 0 then
            enabled = false
          end
          local linter = enabled and (not executable or vim.fn.executable(executable) == 1) and lint.linters[name]
          if linter then
            local cmd = type(linter) == "table" and linter.cmd or name
            if type(cmd) == "function" then
              cmd = cmd()
            end
            if type(cmd) == "table" then
              cmd = cmd[1]
            end
            if type(cmd) == "string" and vim.fn.executable(cmd) == 1 then
              table.insert(valid_linters, name)
            end
          end
        end

        if #valid_linters > 0 then
          lint.try_lint(valid_linters, { wrap_linter = configure_linter })
        elseif not event then
          vim.notify("No available linter for " .. ft, vim.log.levels.WARN)
        end
      end

      vim.api.nvim_create_autocmd({ "BufWritePost", "BufReadPost", "InsertLeave" }, {
        group = lint_augroup,
        callback = function(ev)
          vim.api.nvim_buf_call(ev.buf, function() run_lint(ev.event) end)
        end,
      })

      vim.api.nvim_create_user_command("Lint", function()
        run_lint()
      end, { desc = "Trigger linting for current buffer" })
    end,
  },
}

local function check()
  local root = assert(vim.env.NVIM_SMOKE_ROOT)
  local project = root .. "/lint project"
  vim.fn.mkdir(project .. "/nested", "p")
  vim.fn.writefile({ "extends: default" }, project .. "/.yamllint")
  vim.fn.writefile({ "extends: default", "rules:", "  document-start: disable" }, project .. "/nested/.yamllint.yml")

  local function edit(path, lines)
    vim.fn.writefile(lines, path)
    vim.cmd.edit(vim.fn.fnameescape(path))
    return vim.api.nvim_get_current_buf()
  end
  local function wait_for(buf, linter, code)
    local namespace = require("lint").get_namespace(linter)
    assert(vim.wait(5000, function()
      local diagnostics = vim.diagnostic.get(buf, { namespace = namespace })
      return vim.iter(diagnostics):any(function(diag)
        return diag.code == code or diag.source == code
      end)
    end), "Missing " .. linter .. " diagnostic " .. code)
    return vim.diagnostic.get(buf, { namespace = namespace })
  end

  local first_reads = 0
  local first_read = vim.api.nvim_create_autocmd("BufReadPost", {
    callback = function() first_reads = first_reads + 1 end,
  })
  local python = edit(project .. "/first.py", {
    "def fixture():", "    # TODO: provide a value", "    return missing_name",
  })
  vim.api.nvim_del_autocmd(first_read)
  assert(first_reads == 1, "Opening the first file replayed existing BufReadPost callbacks")
  local function has_marks(name)
    local namespace = vim.api.nvim_get_namespaces()[name]
    return namespace and #vim.api.nvim_buf_get_extmarks(python, namespace, 0, -1, {}) > 0
  end
  assert(vim.wait(3000, function() return has_marks("indent_blankline") and has_marks("todo-comments") end),
    "The first file did not render indent guides and TODO highlights")
  if vim.fn.executable("ruff") == 1 then
    wait_for(python, "ruff", "F821")
  end
  print("First-file hooks ran once and initialized lint and highlights")

  if vim.fn.executable("yamllint") == 1 then
    local yaml = edit(project .. "/outer.yaml", { "foo:  bar" })
    vim.cmd.Lint()
    wait_for(yaml, "yamllint", "document-start")
    yaml = edit(project .. "/nested/inner.yaml", { "foo:  bar" })
    vim.cmd.Lint()
    local diagnostics = wait_for(yaml, "yamllint", "colons")
    assert(#diagnostics == 1, "Nested YAML rules did not take precedence")
  end

  if vim.fn.executable("shellcheck") == 1 then
    local shell = edit(project .. "/with spaces.sh", { "#!/bin/sh", "echo $1" })
    vim.cmd.Lint()
    wait_for(shell, "shellcheck", 2086)
    vim.api.nvim_buf_set_lines(shell, 1, 2, false, { "if" })
    vim.cmd.Lint()
    wait_for(shell, "shellcheck", 1073)
  end

  if vim.fn.executable("fish") == 1 and vim.fn.executable("fish_indent") == 1 then
    local fish = edit(project .. "/with spaces.fish", { "echo ready" })
    vim.api.nvim_buf_set_lines(fish, 1, 1, false, { "  end" })
    vim.cmd.Lint()
    local diagnostics = wait_for(fish, "fish", "fish")
    assert(#diagnostics == 1 and diagnostics[1].lnum == 1 and diagnostics[1].col == 2,
      "Fish syntax check missed the unsaved line or column: " .. vim.inspect(diagnostics))
    vim.api.nvim_buf_set_lines(fish, 0, -1, false, { "function fixture", "echo ready", "end" })
    vim.cmd.write()
    assert(vim.fn.readfile(vim.api.nvim_buf_get_name(fish))[2] == "    echo ready", "Fish did not format on save")
    local lint = require("lint")
    assert(vim.wait(5000, function()
      return #lint.get_running(fish) == 0
        and #vim.diagnostic.get(fish, { namespace = lint.get_namespace("fish") }) == 0
    end), "Fish diagnostics remained after correction")
    print("Fish syntax checks used unsaved text and cleared after formatting")
  end

  local sqlfluff = vim.fn.exepath("sqlfluff")
  if sqlfluff ~= "" then
    vim.fn.mkdir(project .. "/ignored", "p")
    vim.fn.mkdir(project .. "/.venv/bin", "p")
    local project_executable = project .. "/.venv/bin/sqlfluff"
    assert(vim.uv.fs_symlink(sqlfluff, project_executable))
    vim.fn.writefile({
      "[sqlfluff]",
      "dialect = postgres",
      "rules = CP01",
      "[sqlfluff:rules:capitalisation.keywords]",
      "capitalisation_policy = upper",
    }, project .. "/.sqlfluff")
    vim.fn.writefile({ "ignored/" }, project .. "/.sqlfluffignore")
    vim.fn.writefile({
      "[sqlfluff:rules:capitalisation.keywords]",
      "capitalisation_policy = lower",
    }, project .. "/nested/.sqlfluff")
    local cwd = vim.fn.getcwd()
    local outer = edit(project .. "/outer.sql", { "select 1;" })
    local lint = require("lint")
    vim.cmd.Lint()
    wait_for(outer, "sqlfluff", "CP01")
    vim.cmd.write()
    assert(vim.fn.readfile(project .. "/outer.sql")[1] == "SELECT 1;", "SQLFluff did not apply root formatting")
    local inner = edit(project .. "/nested/query.sql", { "SELECT 1;" })
    assert(lint.linters.sqlfluff.cmd() == project_executable, "SQLFluff did not use the project executable")
    assert(require("conform").get_formatter_info("sqlfluff", inner).command == project_executable,
      "SQL formatting did not use the project executable")
    local diagnostic = wait_for(inner, "sqlfluff", "CP01")[1]
    assert(diagnostic.message:find("lower case", 1, true), "The nested SQL rules did not take precedence")
    vim.cmd.write()
    assert(vim.fn.readfile(project .. "/nested/query.sql")[1] == "select 1;", "SQLFluff ignored nested format rules")
    local ignored = edit(project .. "/ignored/query.sql", { "select 1;" })
    vim.cmd.write()
    assert(vim.wait(5000, function() return #lint.get_running(ignored) == 0 end), "SQL lint did not finish")
    assert(vim.fn.readfile(project .. "/ignored/query.sql")[1] == "select 1;", "SQLFluff formatted an ignored file")
    assert(#vim.diagnostic.get(ignored, { namespace = lint.get_namespace("sqlfluff") }) == 0,
      "SQLFluff reported a diagnostic for an ignored file")
    vim.fn.mkdir(project .. "/invalid", "p")
    vim.fn.writefile({ "[sqlfluff]", "dialect = nvim_invalid_dialect" }, project .. "/invalid/.sqlfluff")
    local invalid = edit(project .. "/invalid/query.sql", { "select 1;" })
    local error = wait_for(invalid, "sqlfluff", "config")[1]
    assert(error.message:lower():find("dialect", 1, true), "SQLFluff hid the invalid dialect error")
    assert(vim.fn.getcwd() == cwd, "SQLFluff changed Neovim's working directory")
    print("SQLFluff used the project executable, nested rules and ignore list")
  end

  if vim.fn.executable("golangci-lint") == 1 then
    vim.fn.writefile({ "module example.com/lint", "", "go 1.22" }, project .. "/go.mod")
    local go = edit(project .. "/nested/main.go", {
      "package main", 'import "os"', 'func main() { os.Chdir("."); tagged() }',
    })
    vim.fn.writefile({ "//go:build lint_fixture", "", "package main", "func tagged() {}" }, project .. "/nested/tagged.go")
    vim.cmd("GoBuildTags lint_fixture")
    local cwd = vim.fn.getcwd()
    vim.cmd.normal(" Gl")
    local diagnostics = wait_for(go, "golangcilint", "errcheck")
    assert(#diagnostics == 1 and diagnostics[1].message:find("Chdir", 1, true), vim.inspect(diagnostics))
    assert(vim.fn.getcwd() == cwd, "Go lint changed Neovim's working directory")
    print("Go lint mapping used the selected package and its active build tag")
  end

  if vim.fn.executable("tflint") == 1 then
    vim.fn.writefile({
      "config { disabled_by_default = true }",
      'rule "terraform_unused_declarations" { enabled = true }',
    }, project .. "/.tflint.hcl")
    vim.fn.writefile({ 'variable "sibling" {}' }, project .. "/nested/sibling.tf")
    local buf = edit(project .. "/nested/main.tf", { 'variable "unused" {}' })
    local cwd = vim.fn.getcwd()
    vim.cmd.write()
    local diagnostics = wait_for(buf, "tflint", "terraform_unused_declarations")
    local diagnostic = diagnostics[1]
    assert(#diagnostics == 1 and diagnostic.lnum == 0 and diagnostic.col == 0 and diagnostic.message:find("unused", 1, true),
      "TFLint mapped the wrong file or source position: " .. vim.inspect(diagnostics))
    assert(vim.fn.getcwd() == cwd, "TFLint changed Neovim's working directory")
    print("TFLint uses the nested Terraform module and its parent config")
  end
end

local ok, err = xpcall(check, debug.traceback)
if not ok then
  vim.api.nvim_err_writeln(err)
  vim.cmd("cquit 1")
end
vim.cmd("qa!")

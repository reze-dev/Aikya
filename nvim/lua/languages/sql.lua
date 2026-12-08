local M = {}

local workspace_markers = {
  { ".sqlfluffignore", "pyproject.toml", "uv.lock" },
  { ".sqlfluff", "setup.cfg", "tox.ini", "pep8.ini" },
}

function M.root(file)
  local directory = file ~= "" and vim.fs.dirname(file) or vim.fn.getcwd()
  local git = require("core.project").git_root(directory)
  local dbt = vim.fs.root(directory, "dbt_project.yml")
  if dbt and (not git or vim.fs.relpath(git, dbt)) then return dbt end
  return git or vim.fs.root(directory, workspace_markers) or directory
end

function M.command(file)
  local root = M.root(file)
  local location = file ~= "" and file or root
  local env = vim.fs.root(location, { ".venv", "venv", "pyproject.toml", "uv.lock" })
  if not env or not vim.fs.relpath(root, env) then
    local git = require("core.project").git_root(root)
    local shared_sql_root = not git and env and vim.fs.root(env, ".sqlfluff") == env
    if not shared_sql_root then env = root end
  end
  return require("languages.python").tool(env, "sqlfluff")
end

function M.stdin_args(file)
  return file ~= "" and { "--stdin-filename", file, "-" } or { "-" }
end

return M

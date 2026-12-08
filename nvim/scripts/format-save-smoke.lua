local function check()
  local root = assert(vim.env.NVIM_SMOKE_ROOT) .. "/format"
  if vim.fn.executable("stylua") == 0 then
    print("Skipping save-format smoke check: StyLua unavailable")
    return
  end
  vim.fn.mkdir(root .. "/nested", "p")
  vim.fn.writefile({
    "root = true",
    "[*.lua]", "indent_style = space", "indent_size = 3",
    "[*.txt]", "trim_trailing_whitespace = false",
  }, root .. "/.editorconfig")
  local raw = { "local function fixture()", "return 42", "end" }
  local function open(name)
    local path = root .. "/" .. name
    vim.fn.writefile(raw, path)
    vim.cmd.edit(vim.fn.fnameescape(path))
    return path
  end
  local function disk_line(path)
    return vim.fn.readfile(path)[2]
  end
  local first = open("first.lua")
  local first_buf = vim.api.nvim_get_current_buf()
  assert(vim.bo.shiftwidth == 3, "Neovim did not load EditorConfig")
  local pack = require("core.pack")
  local autoformat = vim.g.disable_autoformat
  vim.g.disable_autoformat = true
  vim.cmd.write()
  vim.g.disable_autoformat = autoformat
  assert(not pack.is_loaded("conform.nvim") and disk_line(first) == "return 42",
    "An opted-out save loaded Conform or changed the file")
  local seen = {}
  local observer = vim.api.nvim_create_autocmd("BufWritePre", {
    buf = 0,
    callback = function() seen[#seen + 1] = vim.fn.getline(2) end,
  })
  vim.cmd.write()
  assert(disk_line(first) == "   return 42", "First write did not use EditorConfig formatting")
  assert(vim.deep_equal(seen, { "   return 42" }), "The first save hook ran twice or saw unformatted text")
  vim.api.nvim_buf_set_lines(0, 0, -1, false, raw)
  vim.cmd.write()
  assert(vim.deep_equal(seen, { "   return 42", "   return 42" }), "Save hook order changed after Conform loaded")
  vim.api.nvim_del_autocmd(observer)
  local whitespace = root .. "/spaces.txt"
  vim.cmd.edit(vim.fn.fnameescape(whitespace))
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "preserve  " })
  vim.cmd.write()
  assert(vim.fn.readfile(whitespace)[1] == "preserve  ", "Default cleanup ignored EditorConfig's whitespace opt-out")
  for extension, filetype in pairs({ md = "markdown", mdx = "markdown.mdx" }) do
    local path = root .. "/prose." .. extension
    vim.cmd.edit(vim.fn.fnameescape(path))
    assert(vim.bo.filetype == filetype, "Unexpected prose filetype for " .. path)
    vim.api.nvim_buf_set_lines(0, 0, -1, false, { "# Heading", "", "hard break  ", "next line" })
    vim.cmd.write()
    assert(vim.fn.readfile(path)[3] == "hard break  ", "Save cleanup removed a Markdown hard break")
    local buf = vim.api.nvim_get_current_buf()
    local highlighter = vim.treesitter.highlighter.active[buf]
    assert(highlighter and highlighter.tree:lang() == "markdown", "Markdown parser did not highlight " .. path)
    assert(vim.wo.foldmethod == "expr" and vim.wo.foldexpr == vim.treesitter.foldexpr,
      "Markdown heading folding did not initialize for " .. path)
    if extension == "mdx" then
      local columns = vim.o.columns
      vim.o.columns = 140
      require("core.pack").load("lualine.nvim")
      require("lualine").refresh({ force = true, place = { "statusline" } })
      local status = vim.api.nvim_eval_statusline(vim.o.statusline, { maxwidth = 140 }).str
      vim.o.columns = columns
      assert(status:find("MDX", 1, true), "Wide statusline did not identify MDX: " .. status)
    end
  end

  vim.fn.writefile({ 'indent_type = "Spaces"', "indent_width = 5" }, root .. "/nested/stylua.toml")
  local second = open("nested/second.lua")
  vim.cmd.write()
  assert(disk_line(second) == "     return 42", "Nearest StyLua config did not take precedence")
  vim.fn.bufload(first_buf)
  vim.api.nvim_buf_set_lines(first_buf, 0, -1, false, raw)
  vim.api.nvim_buf_set_lines(0, 0, -1, false, raw)
  vim.cmd.wall()
  assert(disk_line(first) == "   return 42" and disk_line(second) == "     return 42",
    ":wall did not format each written buffer with its own project options")

  vim.api.nvim_buf_set_lines(0, 0, -1, false, raw)
  local unformatted = raw[2] .. "  "
  vim.api.nvim_buf_set_lines(0, 1, 2, false, { unformatted })
  vim.cmd.FormatToggleBuf()
  vim.cmd.write()
  assert(disk_line(second) == unformatted, "Buffer opt-out did not suppress save cleanup")
  vim.cmd.FormatToggleBuf()
  vim.fn.writefile({}, root .. "/.nvim-format-off")
  vim.cmd.write()
  assert(disk_line(second) == unformatted, "Ancestor project opt-out did not suppress save cleanup")
  vim.cmd.Format()
  assert(vim.wait(5000, function() return vim.fn.getline(2) == "     return 42" end),
    "Manual formatting did not work with the project opt-out")
  assert(disk_line(second) == unformatted and vim.bo.modified, "Manual formatting unexpectedly saved the file")
  vim.cmd.enew({ bang = true })
  vim.bo.filetype = "format_fixture_unmapped"
  local notify, message = vim.notify
  vim.notify = function(text) message = text end
  local ok, err = pcall(vim.cmd.Format)
  vim.notify = notify
  assert(ok, err)
  assert(message and message:find(":ConformInfo", 1, true), "Manual format did not report the unavailable formatter")
  print("First-save hook order, :wall, EditorConfig, local StyLua config and opt-outs passed")
end

local function check_terraform()
  if vim.fn.executable("terraform") == 0 then
    return
  end
  local root = assert(vim.env.NVIM_SMOKE_ROOT) .. "/terraform-format/nested"
  vim.fn.mkdir(root, "p")
  local function save(name, filetype, raw, expected)
    vim.cmd.enew({ bang = true })
    local path = vim.fs.joinpath(root, name)
    vim.cmd.edit(vim.fn.fnameescape(path))
    assert(vim.bo.filetype == filetype, name .. " opened with the wrong filetype")
    vim.api.nvim_buf_set_lines(0, 0, -1, false, raw)
    vim.cmd.write()
    assert(vim.deep_equal(vim.fn.readfile(path), expected), name .. " has unexpected saved contents")
  end
  save("main.tf", "terraform", { "locals {", 'value="yes"', "}" }, { "locals {", '  value = "yes"', "}" })
  save("fixture.tfvars", "terraform-vars", { 'value="yes"' }, { 'value = "yes"' })
  local bake = { 'target "fixture" {', 'context="."', "}" }
  save("docker-bake.hcl", "hcl", bake, bake)
  vim.cmd.edit(vim.fn.fnameescape(root .. "/main.tf"))
  local buf = vim.api.nvim_get_current_buf()
  vim.cmd("Build validate")
  assert(vim.wait(5000, function() return vim.b[buf].ide_build_status ~= "BUILD" end), "Terraform validate timed out")
  assert(vim.b[buf].ide_build_status == "BUILD OK", vim.inspect(vim.fn.getqflist()))
  assert(vim.iter(vim.fn.getqflist()):any(function(item) return item.text:find("Success!", 1, true) end),
    "Terraform validation did not report its result")
  vim.api.nvim_buf_set_lines(buf, 1, 2, false, { "  value = local.missing" })
  vim.cmd.write()
  vim.cmd("Build validate")
  assert(vim.wait(5000, function() return vim.b[buf].ide_build_status == "BUILD FAILED" end),
    "Terraform did not report an invalid local reference")
  local first = vim.fn.getqflist()[1]
  assert(first.bufnr == buf and first.lnum == 2 and first.col > 0 and first.type == "E" and first.valid == 1,
    "Terraform did not produce a navigable diagnostic: " .. vim.inspect(first))
  vim.cmd.cfirst()
  assert(vim.api.nvim_get_current_buf() == buf and vim.fn.line(".") == 2)
  print("Terraform formats .tf and .tfvars on save and leaves Docker Bake HCL alone")
end

local function check_prettier()
  local prettier = vim.fn.exepath("prettier")
  if prettier == "" then return end
  local root = assert(vim.env.NVIM_SMOKE_ROOT) .. "/prettier"
  vim.fn.mkdir(root .. "/nested", "p")
  vim.fn.mkdir(root .. "/node_modules/.bin", "p")
  assert(vim.uv.fs_symlink(prettier, root .. "/node_modules/.bin/prettier"))
  vim.fn.writefile({ "nested/generated.json" }, root .. "/.prettierignore")
  vim.fn.writefile({ "nested/git-ignored.json" }, root .. "/.gitignore")
  vim.fn.writefile({ '{"tabWidth":4}' }, root .. "/nested/.prettierrc.json")
  local function save(name, raw, before_write)
    local file = root .. "/nested/" .. name
    vim.cmd.edit(vim.fn.fnameescape(file))
    vim.api.nvim_buf_set_lines(0, 0, -1, false, raw)
    if before_write then before_write() end
    vim.cmd.write()
    return vim.fn.readfile(file)
  end
  local yaml = save("compose.override.yaml", { "services:", " app:", "  image: alpine" })
  assert(yaml[2] == "    app:", "Prettier did not apply the nested Compose config")
  local info = require("conform").get_formatter_info("prettier", 0)
  assert(info.command == root .. "/node_modules/.bin/prettier", "Prettier did not use the local executable")
  local generated = { '{"a":1}' }
  local client, request
  local lsp_format_requests = 0
  local function watch_formatter()
    if vim.fn.executable("vscode-json-language-server") == 0 then return end
    assert(vim.wait(5000, function()
      client = vim.lsp.get_clients({ bufnr = 0, name = "jsonls", method = "textDocument/formatting" })[1]
      return client ~= nil
    end), "JSON server did not provide formatting")
    request = client.request
    client.request = function(self, method, ...)
      if method == "textDocument/formatting" then
        lsp_format_requests = lsp_format_requests + 1
      end
      return request(self, method, ...)
    end
  end
  local ignored = save("generated.json", generated, watch_formatter)
  if client then client.request = request end
  assert(vim.deep_equal(ignored, generated), "Formatting overwrote an ignored generated file")
  assert(lsp_format_requests == 0, "Save fell back to the JSON server for an ignored file")
  assert(vim.deep_equal(save("git-ignored.json", generated), generated), "Prettier overwrote a Git-ignored file")
  assert(save("settings.json", generated)[1] == '{ "a": 1 }', "Prettier failed to format the ordinary JSON file")
  if client then
    local formatter = require("conform").formatters.prettier
    local command = formatter.command
    formatter.command = "fixture-prettier-unavailable"
    local formatted = save("fallback.json", generated, watch_formatter)
    client.request = request
    formatter.command = command
    assert(lsp_format_requests == 1 and not vim.deep_equal(formatted, generated),
      "JSON server did not format the file when Prettier was unavailable")
    print("Prettier ignore rules take precedence over live JSON LSP formatting")
  end
  print("Project Prettier config, local executable and ancestor ignores passed")
end

local function check_slow_formatter()
  if vim.fn.executable("sh") == 0 or vim.fn.executable("sleep") == 0 then return end
  local file = assert(vim.env.NVIM_SMOKE_ROOT) .. "/slow-format.fixture"
  vim.cmd.enew({ bang = true })
  vim.cmd.edit(vim.fn.fnameescape(file))
  vim.bo.filetype = "format_fixture_slow"
  local conform = require("conform")
  conform.formatters_by_ft.format_fixture_slow = { "fixture_slow" }
  conform.formatters.fixture_slow = { command = "sh", args = { "-c", "exec sleep 8" } }
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "save despite timeout" })
  local notify = vim.notify
  local timed_out
  vim.notify = function(message, ...)
    if message:find("fixture_slow", 1, true) and message:lower():find("timeout", 1, true) then
      timed_out = true
    else
      notify(message, ...)
    end
  end
  local started = vim.uv.hrtime()
  local wrote, err = pcall(vim.cmd.write)
  local elapsed = (vim.uv.hrtime() - started) / 1e6
  vim.wait(1000, function() return timed_out end)
  vim.notify = notify
  assert(wrote, err)
  assert(timed_out, "Timed-out formatter did not report its failure")
  assert(elapsed < 3000, ("Slow formatter held up the write for %.0f ms"):format(elapsed))
  assert(vim.fn.readfile(file)[1] == "save despite timeout", "Formatter timeout discarded the edit")
  print(("A timed-out formatter preserved the write after %.0f ms"):format(elapsed))
end

local ok, err = xpcall(function()
  check()
  check_terraform()
  check_prettier()
  check_slow_formatter()
end, debug.traceback)
if not ok then
  io.stderr:write(err .. "\n")
  vim.cmd("cquit 1")
end
vim.cmd("qa!")

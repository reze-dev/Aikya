-- The fixture has a declaration of square(), then a use of it.
local function check()
  if vim.g.smoke_filetypes then
    assert(vim.g.smoke_filetypes == 1, "The first file replayed an existing FileType handler")
    assert(not vim.bo.formatoptions:find("[cro]"), "The filetype plugin restored automatic comment continuation")
  end
  local server = assert(vim.env.NVIM_SMOKE_SERVER, "Set NVIM_SMOKE_SERVER")
  local started = vim.uv.hrtime()
  local clients
  assert(vim.wait(15000, function()
    clients = vim.lsp.get_clients({ bufnr = 0, name = server })
    return #clients == 1
  end), "Expected one attached " .. server)
  local attach_ms = (vim.uv.hrtime() - started) / 1e6
  local client = clients[1]
  local buf = vim.api.nvim_get_current_buf()
  assert(#vim.lsp.get_clients({ bufnr = buf }) == 1, "Multiple language servers attached")
  assert(not require("core.pack").is_loaded("blink.cmp"), "LSP attachment initialized the completion UI")

  local function request(method, params)
    assert(client:supports_method(method, buf), "Missing method: " .. method)
    local response
    assert(vim.wait(10000, function()
      response = client:request_sync(method, params, 1000, buf)
      return response and (not response.err or response.err.code ~= -32801)
    end, 200), "Timed out waiting for " .. method)
    assert(not response.err, vim.inspect(response.err))
    return response.result
  end

  vim.cmd.normal({ "G$", bang = true })
  assert(vim.fn.search("\\<square\\>", "bW") > 0)
  local params = vim.lsp.util.make_position_params(0, client.offset_encoding)
  local definition
  assert(vim.wait(15000, function()
    definition = request("textDocument/definition", params)
    return type(definition) == "table" and (definition.uri or #definition > 0)
  end, 200), "Definition did not resolve after indexing")
  local hover
  assert(vim.wait(15000, function()
    hover = request("textDocument/hover", params)
    return hover and hover.contents ~= nil
  end, 200), "Hover did not resolve")
  local completion_params = vim.deepcopy(params)
  completion_params.position.character = completion_params.position.character + 3
  local started_completion = vim.uv.hrtime()
  local completion = request("textDocument/completion", completion_params)
  local completion_ms = (vim.uv.hrtime() - started_completion) / 1e6
  assert(type(completion) == "table" and vim.iter(completion.items or completion):any(function(item)
    return item.label:find("square", 1, true) ~= nil
  end), "LSP completion did not include square")
  if server == "gopls" then
    local expected = require("blink.cmp").get_lsp_capabilities(nil, true)
    assert(vim.deep_equal(client.capabilities.textDocument.completion, expected.textDocument.completion),
      "The advertised completion capabilities differ from Blink's pinned implementation")
  end
  local refs = vim.tbl_extend("force", params, { context = { includeDeclaration = true } })
  assert(#(request("textDocument/references", refs) or {}) >= 2, "References did not include the definition and call")
  if server == "gopls" then
    for _, opts in ipairs({
      { source = "lsp_symbols" },
      { source = "lsp_workspace_symbols", search = "square" },
    }) do
      local picker = Snacks.picker.pick(opts)
      assert(vim.wait(5000, function()
        return not picker:is_active() and vim.iter(picker:items()):any(function(item)
          return item.name == "square"
        end)
      end), opts.source .. " did not find the Go declaration")
      picker:close()
    end
    local filter = { bufnr = buf }
    local toggle = assert(vim.fn.maparg(vim.g.mapleader .. "lh", "n", false, true).callback)
    assert(vim.lsp.inlay_hint.is_enabled(filter), "Go inlay hints did not activate")
    toggle()
    assert(not vim.lsp.inlay_hint.is_enabled(filter), "The inlay-hint mapping did not disable hints")
    toggle()
    assert(vim.lsp.inlay_hint.is_enabled(filter), "The inlay-hint mapping did not restore hints")
    print("Go document and workspace symbol pickers and inlay-hint toggle passed")
  end
  params.newName = "square_renamed"
  local rename = request("textDocument/rename", params)
  assert(rename and (rename.changes or rename.documentChanges), "Rename did not return edits")
  vim.lsp.util.apply_workspace_edit(rename, client.offset_encoding)
  local text = table.concat(vim.api.nvim_buf_get_lines(buf, 0, -1, false), "\n")
  assert(select(2, text:gsub("square_renamed", "")) >= 2, "Rename did not affect declaration and call")
  local formatter = require("conform")
  local finished, failure
  formatter.format({ bufnr = buf, async = true, lsp_format = "fallback" }, function(err)
    failure, finished = err, true
  end)
  assert(vim.wait(5000, function() return finished end), "Formatting did not finish")
  assert(not failure, failure)
  if server == "gopls" then
    vim.api.nvim_buf_set_lines(buf, 1, 1, false, { 'import "os"' })
    assert(vim.wait(5000, function()
      return vim.iter(vim.diagnostic.get(buf)):any(function(diagnostic)
        return diagnostic.message:find("imported and not used", 1, true)
      end)
    end), "Go did not diagnose the unused import")
    vim.lsp.buf.code_action({ apply = true, context = { only = { "source.organizeImports" } } })
    assert(vim.wait(5000, function()
      return not table.concat(vim.api.nvim_buf_get_lines(buf, 0, -1, false), "\n"):find('import "os"', 1, true)
    end), "Go organize-imports action did not remove the unused import")
    print("Go organize-imports action applied")
  end
  local lines = vim.api.nvim_buf_get_lines(buf, 0, -1, false)
  local changed = false
  for i, line in ipairs(lines) do
    local replacement, count = line:gsub("square_renamed%(%s*2%s*%)", 'square_renamed("wrong type")')
    if count > 0 then
      lines[i], changed = replacement, true
    end
  end
  assert(changed, "Could not introduce a type error")
  vim.api.nvim_buf_set_lines(buf, 0, -1, false, lines)
  assert(vim.wait(15000, function()
    return #vim.diagnostic.get(buf, { severity = vim.diagnostic.severity.ERROR }) > 0
  end, 100), "The server did not report a type error")
  print(("%s attach %.1f ms, LSP completion reply %.1f ms. Definition, hover, rename, format and diagnostics passed.")
    :format(server, attach_ms, completion_ms))
  if server == "gopls" then
    local function map(lhs, mode)
      return vim.fn.maparg(lhs, mode or "n", false, true)
    end
    local definition_map = map("gd")
    assert(definition_map.buffer == 1 and definition_map.desc == "LSP: Go to definition")
    assert(map("<leader>ca", "x").desc == "LSP: Code action")
    local second = assert(vim.lsp.start({
      name = "gopls-lifecycle-fixture",
      cmd = client.config.cmd,
      root_dir = client.config.root_dir,
    }, { bufnr = buf }))
    assert(second ~= client.id)
    assert(vim.wait(5000, function()
      return #vim.lsp.get_clients({ bufnr = buf, method = "textDocument/definition" }) == 2
    end), "Second gopls client did not attach")
    assert(map("gd").callback == definition_map.callback, "Second provider replaced the existing mapping")
    assert(client:supports_method("textDocument/foldingRange", buf))
    vim.treesitter.stop(buf)
    local custom_window = vim.api.nvim_get_current_win()
    vim.cmd.new()
    vim.wo.foldmethod = "manual"
    vim.wo.foldexpr = "0"
    vim.cmd.buffer(buf)
    assert(vim.wo.foldmethod == "expr" and vim.wo.foldexpr == vim.lsp.foldexpr,
      "New split did not get LSP folding for the already-attached buffer")
    vim.wo[custom_window][0].foldmethod = "indent"
    vim.keymap.set("x", "<leader>ca", function() end, { buf = buf, desc = "Fixture override" })
    vim.lsp.buf_detach_client(buf, client.id)
    assert(map("gd").callback == definition_map.callback, "Mapping was removed while a provider remained")
    assert(vim.wo.foldexpr == vim.lsp.foldexpr, "LSP folding was removed while a provider remained")
    vim.lsp.buf_detach_client(buf, second)
    assert(vim.wo.foldmethod == "manual" and vim.wo.foldexpr == "0", "Last detach left stale LSP folding")
    assert(vim.wo[custom_window][0].foldmethod == "indent", "Detach reset a user-selected fold method")
    assert(map("gd").buffer ~= 1 and map("<leader>ca").buffer ~= 1, "Stale LSP mapping survived last detach")
    assert(map("<leader>ca", "x").desc == "Fixture override", "Detach removed a user replacement")
    print("LSP mappings survived a shared capability and were released after the last provider detached")
  end
end

local ok, err = xpcall(check, debug.traceback)
if not ok then
  io.stderr:write(err .. "\n")
  vim.cmd("cquit 1")
end
vim.cmd("qa!")

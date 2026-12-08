local ok, err = xpcall(function()
  local root = vim.fn.getcwd()
  local importer = vim.api.nvim_get_current_buf()
  local server = vim.env.NVIM_SMOKE_TYPESCRIPT_SERVER or "ts_ls"
  assert(vim.wait(8000, function()
    return #vim.lsp.get_clients({ bufnr = importer, name = server, method = "workspace/willRenameFiles" }) == 1
  end), server .. " rename provider missing")
  local client = vim.lsp.get_clients({ bufnr = importer, name = server })[1]
  assert(#vim.lsp.get_clients({ bufnr = importer, _uninitialized = true }) == 1, "Duplicate TypeScript clients attached")
  local params = { textDocument = { uri = vim.uri.from_buf(importer) }, position = { line = 0, character = 9 } }
  assert(vim.wait(8000, function()
    local reply = client:request_sync("textDocument/definition", params, 1000, importer)
    return reply and type(reply.result) == "table" and #reply.result > 0
  end, 100), "TypeScript could not resolve the import before the move")
  vim.cmd.edit("original.ts")
  local harpoon = require("core.harpoon")
  require("core.pack").load({ "harpoon" })
  local list = harpoon.list()
  list:add()
  vim.cmd.Oil()
  assert(vim.wait(5000, function() return vim.api.nvim_buf_line_count(0) >= 3 end))
  local edited
  for row, line in ipairs(vim.api.nvim_buf_get_lines(0, 0, -1, false)) do
    if line:find("original.ts", 1, true) then
      vim.api.nvim_buf_set_lines(0, row - 1, row, false, { (line:gsub("original%.ts", "renamed.ts")) })
      edited = true
      break
    end
  end
  assert(edited)
  vim.cmd.write()
  assert(vim.wait(6000, function()
    return vim.uv.fs_stat(root .. "/renamed.ts") and vim.api.nvim_buf_get_lines(importer, 0, 1, false)[1]:find("./renamed",1,true)
  end), vim.inspect(vim.api.nvim_buf_get_lines(importer, 0, -1, false)))
  assert(vim.wait(5000, function()
    local mark = list:get(1)
    return mark and mark.value == "renamed.ts"
  end), "Harpoon mark did not follow the renamed TypeScript file")
  vim.cmd.buffer(importer)
  vim.api.nvim_win_set_cursor(0, { 2, #"console.log(" })
  vim.api.nvim_feedkeys("gd", "mx", false)
  assert(vim.wait(5000, function()
    return vim.api.nvim_buf_get_name(0) == root .. "/renamed.ts"
      and vim.fn.expand("<cword>") == "n"
  end), "Go to definition did not reach the exported symbol after the Oil rename")
  vim.cmd.buffer(importer)
  list:select(1)
  assert(vim.api.nvim_buf_get_name(0) == root .. "/renamed.ts", "The updated Harpoon slot opened the wrong file")
  print("Oil rename updated the TypeScript import, definition jump and Harpoon destination (" .. server .. ")")
end, debug.traceback)
if not ok then
  io.stderr:write(err .. "\n")
  vim.cmd("cquit 1")
end
vim.cmd("qa!")

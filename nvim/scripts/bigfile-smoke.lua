local function check()
  local root = assert(vim.env.NVIM_SMOKE_ROOT) .. "/bigfile"
  vim.fn.mkdir(root, "p")
  local small = root .. "/small.md"
  local large = root .. "/large.md"
  vim.fn.writefile({ "# small" }, small)
  local lines = {}
  for _ = 1, 1025 do lines[#lines + 1] = ("word "):rep(205) end
  vim.fn.writefile(lines, large)

  vim.cmd.edit(vim.fn.fnameescape(small))
  assert(vim.bo.undofile and not vim.bo.swapfile and vim.wo.spell)
  vim.api.nvim_buf_set_lines(0, 0, 1, false, { "# edited" })
  vim.cmd.write()
  assert(vim.uv.fs_stat(vim.fn.undofile(small)), "Normal Markdown did not persist undo history")

  vim.cmd.Oil()
  local oil = require("oil")
  assert(vim.wait(5000, function()
    for row = 1, vim.api.nvim_buf_line_count(0) do
      local entry = oil.get_entry_on_line(0, row)
      if entry and entry.name == "large.md" then
        vim.api.nvim_win_set_cursor(0, { row, 0 })
        return true
      end
    end
  end), "Oil did not list the large file")
  oil.select()
  assert(vim.wait(5000, function() return vim.api.nvim_buf_get_name(0) == large end), "Oil did not open the large file")
  local buf = vim.api.nvim_get_current_buf()
  assert(vim.b.bigfile and not vim.bo.undofile and not vim.bo.swapfile and not vim.wo.spell)
  assert(vim.bo.syntax == "OFF", "Large-file syntax was not disabled")
  vim.api.nvim_buf_set_lines(0, 0, 1, false, { "# edited large file" })
  vim.cmd.write()
  assert(not vim.uv.fs_stat(vim.fn.undofile(large)), "Large file persisted undo history")

  vim.fn.writefile({ "# now small" }, large)
  vim.cmd.edit({ bang = true })
  assert(vim.api.nvim_get_current_buf() == buf)
  assert(not vim.b.bigfile and vim.bo.undofile and not vim.bo.swapfile and vim.bo.syntax ~= "OFF")
  vim.api.nvim_buf_set_lines(0, 0, 1, false, { "# edited smaller file" })
  vim.cmd.write()
  assert(vim.uv.fs_stat(vim.fn.undofile(large)), "Undo history was not restored after the file shrank")
  print("Oil large-file opening and persistent undo across a size change passed")
end

local ok, err = xpcall(check, debug.traceback)
if not ok then
  io.stderr:write(err .. "\n")
  vim.cmd("cquit 1")
end
vim.cmd("qa!")

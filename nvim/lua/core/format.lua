local M = {}

function M.autoformat_enabled(buf)
  if vim.bo[buf].buftype ~= "" or vim.b[buf].bigfile or vim.b[buf].disable_autoformat or vim.g.disable_autoformat then
    return false
  end
  local file = vim.api.nvim_buf_get_name(buf)
  return file == "" or not vim.fs.root(file, ".nvim-format-off")
end

return M

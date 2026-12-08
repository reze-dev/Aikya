-- For live workflow smoke tests. Measures the current statusline evaluation
-- with the tested state already reached, independent of terminal redraw.
return function(label, switch)
  require("lualine").refresh({ force = true, place = { "statusline" } })
  local format = vim.o.statusline
  assert(format:find("lualine", 1, true), "Evil-lualine is not active")
  local opts = { maxwidth = 160 }
  local started = vim.uv.hrtime()
  local count = switch and 100 or 500
  for index = 1, count do
    if switch then switch(index) end
    vim.api.nvim_eval_statusline(format, opts)
  end
  print(("Statusline during %s: %.2f µs per iteration"):format(label, (vim.uv.hrtime() - started) / (1000 * count)))
end

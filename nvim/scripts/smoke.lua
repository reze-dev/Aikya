-- Run inside a fresh Neovim instance with the normal configuration loaded.
local function check()
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "alpha", " beta", " gamma", "delta" })
  vim.api.nvim_buf_set_mark(0, "z", 4, 1, {})
  vim.api.nvim_win_set_cursor(0, { 1, 2 })
  vim.api.nvim_feedkeys("3J", "mx", false)
  assert(vim.deep_equal(vim.api.nvim_buf_get_lines(0, 0, -1, false), { "alpha beta gamma", "delta" }),
    "J did not honor the join count")
  assert(vim.deep_equal(vim.api.nvim_win_get_cursor(0), { 1, 2 }), "J moved the cursor")
  assert(vim.deep_equal(vim.api.nvim_buf_get_mark(0, "z"), { 2, 1 }), "J overwrote mark z")
  vim.cmd.enew({ bang = true })

  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "one", "two", "last" })
  vim.fn.setreg('"', { "unnamed" }, "V")
  vim.fn.setreg("a", { "named" }, "V")
  vim.api.nvim_feedkeys('GV"a p', "mx", false)
  assert(vim.deep_equal(vim.api.nvim_buf_get_lines(0, 0, -1, false), { "one", "two", "named" }),
    "Visual paste did not replace the last line using the selected register")
  assert(vim.fn.getreg('"') == "unnamed\n" and vim.fn.getreg("a") == "named\n",
    "Visual paste changed a register")
  vim.api.nvim_feedkeys("k.", "mx", false)
  assert(vim.deep_equal(vim.api.nvim_buf_get_lines(0, 0, -1, false), { "one", "named", "named" }),
    "Dot did not repeat the Visual paste")
  vim.cmd.enew({ bang = true })

  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "abc", "def", "ghi" })
  vim.fn.setreg('"', "X", "v")
  vim.api.nvim_feedkeys(vim.keycode("<C-v>jl p"), "mx", false)
  assert(vim.deep_equal(vim.api.nvim_buf_get_lines(0, 0, -1, false), { "Xc", "Xf", "ghi" }),
    "Visual paste did not replace the selected block")
  assert(vim.fn.getreg('"') == "X", "Blockwise paste changed the unnamed register")
  vim.cmd.enew({ bang = true })

  local buf = vim.api.nvim_get_current_buf()
  vim.api.nvim_buf_set_lines(buf, 0, -1, false, { "first", "second", "third" })
  vim.fn.setqflist({
    { bufnr = buf, lnum = 1, text = "first" },
    { bufnr = buf, lnum = 2, text = "second" },
    { bufnr = buf, lnum = 3, text = "third" },
  })
  vim.api.nvim_feedkeys("2]q", "mx", false)
  assert(vim.api.nvim_win_get_cursor(0)[1] == 3, "2]q did not advance two quickfix entries")
  vim.api.nvim_feedkeys("2[q", "mx", false)
  assert(vim.api.nvim_win_get_cursor(0)[1] == 1, "2[q did not go back two quickfix entries")
  vim.fn.setqflist({}, "f")
  vim.cmd.enew({ bang = true })

  assert(require("core.pack").load("nvim-lspconfig"))
  local source = vim.api.nvim_get_current_buf()
  vim.api.nvim_buf_set_lines(source, 0, -1, false, { "start", "a", "b", "c", "d", "e", "end" })
  local diagnostics = vim.api.nvim_create_namespace("smoke-diagnostic-keymaps")
  local items = {}
  for line = 1, 5 do
    items[#items + 1] = {
      lnum = line, col = 0, message = "Diagnostic " .. line,
      severity = line % 2 == 0 and vim.diagnostic.severity.WARN or vim.diagnostic.severity.ERROR,
    }
  end
  vim.diagnostic.set(diagnostics, source, items)
  vim.api.nvim_feedkeys("2]d", "mx", false)
  assert(vim.fn.line(".") == 3, "The diagnostic jump did not honor its count")
  vim.api.nvim_feedkeys("G2[e", "mx", false)
  assert(vim.fn.line(".") == 4, "The error jump did not honor its count and severity")
  assert(vim.wait(2000, function()
    return vim.iter(vim.api.nvim_list_wins()):any(function(win)
      return vim.api.nvim_win_get_config(win).relative ~= ""
        and table.concat(vim.api.nvim_buf_get_lines(vim.api.nvim_win_get_buf(win), 0, -1, false), "\n")
          :find("Diagnostic 3", 1, true)
    end)
  end), "The counted error jump did not preview the destination diagnostic")
  assert(vim.api.nvim_get_current_buf() == source, "The diagnostic preview took focus")
  vim.diagnostic.reset(diagnostics, source)
  vim.cmd.enew({ bang = true })

  require("core.pack").load({ "neotest", "harpoon", "nvim-dap" })
  local adapters = {}
  for _, adapter in ipairs(require("neotest.config").adapters) do
    assert(type(adapter.discover_positions) == "function", adapter.name)
    adapters[adapter.name] = true
  end
  for _, name in ipairs({ "rustaceanvim", "neotest-golang", "neotest-gtest", "neotest-python" }) do
    assert(adapters[name], "Missing Neotest adapter: " .. name)
  end

  local list = require("harpoon"):list()
  assert(type(list:length()) == "number", "Harpoon list unavailable")
  require("core.pack").load({ "lualine.nvim", "oil.nvim", "snacks.nvim" })
  assert(require("core.pack").load("bufferline.nvim"), "Bufferline did not load")
  local highlights = require("bufferline.highlights")
  local group = "BufferLineSmoke"
  vim.api.nvim_set_hl(0, group, { fg = 0x112233 })
  highlights.set(group, { fg = "#445566" })
  assert(vim.api.nvim_get_hl(0, { name = group }).fg == 0x112233, "Bufferline overwrote a theme highlight")
  highlights.set(group, { fg = "#445566", default = false })
  assert(vim.api.nvim_get_hl(0, { name = group }).fg == 0x445566, "Bufferline ignored an explicit highlight override")
  local themes = vim.fn.getcompletion("base46-", "color")
  assert(#themes > 10, "Base46 catalogue is missing")
  for _, theme in ipairs(themes) do
    vim.cmd.colorscheme(theme)
    for group, target in pairs({
      OilDir = "Directory",
      HarpoonBorder = "FloatBorder",
      SnacksPickerMatch = "Special",
      DapStoppedLine = "Visual",
    }) do
      assert(vim.api.nvim_get_hl(0, { name = group }).link == target, theme .. ": " .. group)
    end
    assert(vim.api.nvim_get_hl(0, { name = "lualine_c_normal" }).bg, theme .. ": evil-lualine palette")
  end
  print(("Verified highlight links and evil-lualine palette for %d Base46 themes"):format(#themes))

  vim.cmd.DapViewOpen()
  assert(vim.iter(vim.api.nvim_list_wins()):any(function(win)
    return vim.bo[vim.api.nvim_win_get_buf(win)].filetype == "dap-view"
  end), "DAP View did not open")
  vim.cmd.DapViewClose()
  assert(vim.v.errmsg == "", vim.v.errmsg)

  vim.cmd.checkhealth("vim.deprecated")
  local report = vim.api.nvim_get_current_buf()
  assert(vim.wait(4000, function() return vim.bo[report].filetype == "checkhealth" end),
    "The deprecation check did not finish")
  local text = table.concat(vim.api.nvim_buf_get_lines(report, 0, -1, false), "\n")
  assert(text:find("No deprecated functions detected", 1, true), text)
  print("Neovim reported no deprecated functions after editor plugin setup")
end

local ok, err = xpcall(check, debug.traceback)
if not ok then
  io.stderr:write(tostring(err) .. "\n")
  vim.cmd("cquit 1")
end
print("Neotest, Harpoon and DAP View passed")
vim.cmd("qa!")

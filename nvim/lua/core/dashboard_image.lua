local M = { background = "#0f1218" }
local api = vim.api
local namespace = api.nvim_create_namespace("dashboard_image")
local panel = vim.fs.joinpath(vim.fs.dirname(vim.fs.dirname(vim.fs.dirname(debug.getinfo(1, "S").source:sub(2)))),
  "assets", "dashboard-panel.png")
local images = {}
local next_id = vim.uv.hrtime() % 0x7fffff
local placeholder = vim.fn.nr2char(0x10eeee)
local marks = {}
local tmux_cached
local tmux_checked_ns
local TMUX_CACHE_TTL_NS = 250 * 1e6
-- Row and column indices from the Kitty graphics protocol's diacritic table.
local diacritics = [[
0305 030D 030E 0310 0312 033D 033E 033F 0346 034A 034B 034C 0350 0351 0352 0357 035B 0363 0364 0365
0366 0367 0368 0369 036A 036B 036C 036D 036E 036F 0483 0484 0485 0486 0487 0592 0593 0594 0595 0597
0598 0599 059C 059D 059E 059F 05A0 05A1 05A8 05A9 05AB 05AC 05AF 05C4 0610 0611 0612 0613 0614 0615
0616 0617 0657 0658 0659 065A 065B 065D 065E 06D6 06D7 06D8 06D9 06DA 06DB 06DC 06DF 06E0 06E1 06E2
06E4 06E7 06E8 06EB 06EC 0730 0732 0733 0735 0736 073A 073D 073F 0740 0741 0743 0745 0747 0749 074A
07EB 07EC 07ED 07EE 07EF 07F0 07F1 07F3 0816 0817 0818 0819 081B 081C 081D 081E 081F 0820 0821 0822
0823 0825 0826 0827 0829 082A 082B 082C 082D 0951 0953 0954 0F82 0F83 0F86 0F87 135D 135E 135F 17DD
193A 1A17 1A75 1A76 1A77 1A78 1A79 1A7A 1A7B 1A7C 1B6B 1B6D 1B6E 1B6F 1B70 1B71 1B72 1B73 1CD0 1CD1
1CD2 1CDA 1CDB 1CE0 1DC0 1DC1 1DC3 1DC4 1DC5 1DC6 1DC7 1DC8 1DC9 1DCB 1DCC 1DD1 1DD2 1DD3 1DD4 1DD5
1DD6 1DD7 1DD8 1DD9 1DDA 1DDB 1DDC 1DDD 1DDE 1DDF 1DE0 1DE1 1DE2 1DE3 1DE4 1DE5 1DE6 1DFE 20D0 20D1
20D4 20D5 20D6 20D7 20DB 20DC 20E1 20E7 20E9 20F0 2CEF 2CF0 2CF1 2DE0 2DE1 2DE2 2DE3 2DE4 2DE5 2DE6
2DE7 2DE8 2DE9 2DEA 2DEB 2DEC 2DED 2DEE 2DEF 2DF0 2DF1 2DF2 2DF3 2DF4 2DF5 2DF6 2DF7 2DF8 2DF9 2DFA
2DFB 2DFC 2DFD 2DFE 2DFF A66F A67C A67D A6F0 A6F1 A8E0 A8E1 A8E2 A8E3 A8E4 A8E5 A8E6 A8E7 A8E8 A8E9
A8EA A8EB A8EC A8ED A8EE A8EF A8F0 A8F1 AAB0 AAB2 AAB3 AAB7 AAB8 AABE AABF AAC1 FE20 FE21 FE22 FE23
FE24 FE25 FE26 10A0F 10A38 1D185 1D186 1D187 1D188 1D189 1D1AA 1D1AB 1D1AC 1D1AD 1D242 1D243 1D244
]]
for code in diacritics:gmatch("%x+") do
  marks[#marks + 1] = vim.fn.nr2char(tonumber(code, 16))
end

local function tmux_option(...)
  local result = vim.system({ "tmux", ... }, { text = true, timeout = 150 }):wait()
  return result.code == 0 and vim.trim(result.stdout) or ""
end

local function tmux_supports_kitty()
  local now = vim.uv.hrtime()
  if tmux_cached ~= nil and tmux_checked_ns and (now - tmux_checked_ns) < TMUX_CACHE_TTL_NS then
    return tmux_cached
  end
  local pane = vim.env.TMUX_PANE or ""
  local out = pane ~= "" and tmux_option("display-message", "-p", "-t", pane, "#{client_termname}|#{allow-passthrough}") or ""
  local terminal, passthrough = out:match("^(.*)|(.*)$")
  tmux_cached = terminal == "xterm-kitty" and (passthrough == "on" or passthrough == "all")
  tmux_checked_ns = now
  return tmux_cached
end

local function supported()
  if vim.env.NVIM_DASHBOARD_TEXT == "1" or not vim.o.termguicolors or not api.nvim_ui_send then
    return false
  end
  local ui = api.nvim_list_uis()[1]
  if not ui or not ui.stdout_tty or vim.env.ZELLIJ then
    return false
  end
  if vim.env.TMUX then
    return tmux_supports_kitty()
  end
  return vim.env.TERM == "xterm-kitty" or vim.env.KITTY_WINDOW_ID ~= nil
end

local function send(options, data)
  local command = "\27_Gq=2," .. options .. (data and (";" .. data) or "") .. "\27\\"
  if vim.env.TMUX then
    command = "\27Ptmux;" .. command:gsub("\27", "\27\27") .. "\27\\"
  end
  api.nvim_ui_send(command)
end

local function upload(id)
  if not vim.env.SSH_CONNECTION and not vim.env.SSH_CLIENT then
    send("a=t,f=100,t=f,i=" .. id, vim.base64.encode(panel))
    return true
  end

  -- The terminal cannot open a path on the other end of an SSH connection.
  local file = io.open(panel, "rb")
  if not file then return false end
  local data = vim.base64.encode(file:read("*a"))
  file:close()
  for start = 1, #data, 4096 do
    local more = start + 4096 <= #data and 1 or 0
    local header = start == 1 and ("a=t,f=100,i=" .. id .. ",") or ""
    send(header .. "m=" .. more, data:sub(start, start + 4095))
  end
  return true
end

local function clear(buf)
  local image = images[buf]
  if image then
    images[buf] = nil
    send("a=d,d=I,i=" .. image.id)
    return true
  end
end

function M.layout(win)
  if not supported() or vim.fn.filereadable(panel) ~= 1 then
    return
  end
  local width, height = api.nvim_win_get_width(win), api.nvim_win_get_height(win)
  local size = require("snacks.image.terminal").size()
  local cell_width, cell_height = size.cell_width, size.cell_height
  if cell_width <= 0 or cell_height <= 0 then
    cell_width, cell_height = 9, 18
  end
  -- Preserve the reference margins and aspect ratio in physical pixels.
  local scale = math.min(width * cell_width / 1672, height * cell_height / 941,
    #marks * cell_width / 1280, #marks * cell_height / 768)
  local cols = math.floor(1280 * scale / cell_width + 0.5)
  local rows = math.floor(768 * scale / cell_height + 0.5)
  if cols < 68 or rows < 21 then
    return
  end
  return { cols = cols, rows = rows }
end

function M.reset(buf)
  api.nvim_buf_clear_namespace(buf, namespace, 0, -1)
  local image = images[buf]
  if image and image.active then
    clear(buf)
    return true
  end
end

function M.draw(buf, row, col, layout, stats_row, stats_col)
  local image = images[buf]
  local returning_from_text = image and not image.active
  if not image then
    next_id = next_id % 0xffffff + 1
    image = { id = next_id }
    if not upload(image.id) then return end
    images[buf] = image
    api.nvim_create_autocmd({ "BufWipeout", "BufDelete" }, {
      buffer = buf,
      once = true,
      callback = function() clear(buf) end,
    })
  end
  image.active = true
  local placement = ("a=p,U=1,p=1,i=%d,c=%d,r=%d"):format(image.id, layout.cols, layout.rows)
  if image.cols ~= layout.cols or image.rows ~= layout.rows then
    send(placement)
    image.cols, image.rows = layout.cols, layout.rows
  end
  local highlight = "DashboardImageCell" .. image.id
  api.nvim_set_hl(0, highlight, { fg = image.id, bg = M.background, nocombine = true })
  api.nvim_buf_clear_namespace(buf, namespace, 0, -1)
  for y = 1, layout.rows do
    local cells = {}
    local width = y == stats_row and stats_col or layout.cols
    for x = 1, width do
      cells[x] = placeholder .. marks[y] .. marks[x]
    end
    api.nvim_buf_set_extmark(buf, namespace, row + y - 1, 0, {
      virt_text = { { table.concat(cells), highlight } },
      virt_text_win_col = col,
    })
  end
  if returning_from_text then
    -- Repaint after the TUI has cleared the old compact frame.
    vim.defer_fn(function()
      if images[buf] == image and image.active and image.cols == layout.cols and image.rows == layout.rows then
        send(placement)
      end
    end, 40)
  end
end

return M

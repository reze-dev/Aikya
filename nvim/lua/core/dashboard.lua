local M = {}
local startup_ms
local dashboard_start = vim.uv.hrtime()
local namespace = vim.api.nvim_create_namespace("dashboard_portrait")
local installed = {}
local image

local shortcuts = {
  { "f", "󰈞", "Find files", ":lua Snacks.picker.files()" },
  { "g", "󰱼", "Search text", ":lua Snacks.picker.grep()" },
  { "e", "󰙅", "Explore files", ":Oil" },
  { "r", "", "Recent files", ":lua Snacks.picker.recent()" },
  { "p", "", "Projects", ":lua Snacks.picker.projects()" },
  { "s", "", "Restore session", ":lua require('persistence').load()" },
  { "n", "", "New buffer", ":ene | startinsert" },
  { "q", "󰈆", "Quit", ":qa" },
}

-- Snacks owns the buffer, dimensions, resizing, cursor, and action mappings.
-- Overlay one precolored chunk list per row after Snacks writes the buffer.
local function paint(dashboard, height)
  vim.api.nvim_create_autocmd("User", {
    pattern = "SnacksDashboardUpdatePost",
    once = true,
    group = dashboard.augroup,
    callback = function()
      local buf = dashboard.buf
      local tick = vim.api.nvim_buf_get_changedtick(buf)
      vim.schedule(function()
        if not vim.api.nvim_buf_is_valid(buf) or vim.api.nvim_buf_get_changedtick(buf) ~= tick then return end
        local art = require("core.dashboard_art.h" .. height)
        if not installed[art] then
          for name, style in pairs(art.styles) do
            vim.api.nvim_set_hl(0, name, style)
          end
          installed[art] = true
        end
        for y, chunks in ipairs(art.rows) do
          vim.api.nvim_buf_set_extmark(buf, namespace, dashboard.row + y - 1, 0, {
            virt_text = chunks, virt_text_win_col = math.floor(dashboard.col),
          })
        end
      end)
    end,
  })
end

local function centered(text, width)
  local text_w = vim.api.nvim_strwidth(text)
  return (" "):rep(math.max(0, math.floor((width - text_w) / 2))) .. text
end

local function stats()
  local plugins = require("core.pack").stats()
  local count = ("%d/%d"):format(plugins.loaded, plugins.count)
  return count, startup_ms and (" plugins  ·  %.2f ms"):format(startup_ms) or " plugins"
end

local function pick_banner(width)
  for _, variant in ipairs(require("core.dashboard_art.banner")) do
    if variant.width <= width then
      return variant
    end
  end
end

local function text_sections(dashboard)
  local size = dashboard:size()
  -- Require enough room for both the portrait and a full-width right column
  -- so side-by-side tiling and splits collapse cleanly into one column.
  local two_col = size.width >= 94 and size.height >= 24
  local gap = size.width >= 110 and 6 or 3
  local art_width, height
  if two_col then
    local available_height = math.max(math.floor(size.height * 0.91), math.min(24, size.height - 2))
    for _, tile in ipairs(require("core.dashboard_art")) do
      local h, w = tile.height, tile.width
      if h <= available_height and w + gap * 2 + 1 + 48 <= size.width - 2 then
        height, art_width = h, w
        break
      end
    end
  end
  height = height or math.min(34, math.max(#shortcuts + 2, size.height - 2))
  local left = art_width and art_width + 2 * gap + 1 or 0
  local max_right = math.max(24, size.width - left - 2)
  local width = art_width
    and math.min(math.max(48, math.floor(art_width * 1.35)), max_right)
    or math.min(60, max_right)
  dashboard.opts.width = left + width
  vim.api.nvim_buf_clear_namespace(dashboard.buf, namespace, 0, -1)

  local rows = {}
  for y = 1, height do
    local prefix = {}
    if art_width then
      prefix = { { (" "):rep(art_width + gap) }, { "│", hl = "Comment" }, { (" "):rep(gap) } }
    end
    rows[y] = { text = prefix }
  end
  local function put(y, text, hl)
    if rows[y] then
      table.insert(rows[y].text, { text, hl = hl })
    end
  end
  if art_width then paint(dashboard, height) end

  local cyan, blue = "SnacksDashboardIcon", "SnacksDashboardHeader"
  local first = 1
  if height >= 22 then
    local sys, runtime = "SYS.01 // ONLINE", "RUNTIME // " .. (jit and "LUAJIT" or "LUA")
    if width < #sys + #runtime + 1 then runtime = "" end
    if width < #sys then sys = "SYS.01" end
    put(1, sys .. (" "):rep(math.max(1, width - #sys - #runtime)) .. runtime, cyan)

    local start = math.max(2, math.floor(height * 0.08) + 1)
    local lettering = pick_banner(width)
    if lettering then
      for i, row_text in ipairs(lettering.rows) do
        put(start + i - 1, centered(row_text, width), cyan)
      end
    else
      put(start, centered("NEOVIM", width), cyan)
    end
    local subtitle = math.max(start + (lettering and #lettering.rows or 1) + 1, math.floor(height * 0.31))
    local title = width >= 32 and "S Y S T E M S   I D E" or "SYSTEMS IDE"
    if width >= #title + 8 then
      local rule = ("─"):rep(math.max(0, math.floor((width - #title - 4) / 2)))
      put(subtitle, rule .. "  ", "Comment")
      put(subtitle, title, cyan)
      put(subtitle, "  " .. rule, "Comment")
    else
      put(subtitle, centered(title, width), cyan)
    end
    first = math.min(math.max(subtitle + 2, math.floor(height * 0.39)), height - #shortcuts - 2)
  elseif height >= 15 then
    local lettering = pick_banner(math.min(width, 49))
    local banner_h = 1
    if lettering then
      banner_h = #lettering.rows
      for i, row_text in ipairs(lettering.rows) do
        put(i, centered(row_text, width), cyan)
      end
    else
      put(1, centered("NEOVIM", width), cyan)
    end
    first = math.min(banner_h + 2, height - #shortcuts)
  else
    put(1, centered("NEOVIM", width), cyan)
    first = math.min(2, math.max(1, height - #shortcuts + 1))
  end

  local bottom_reserve = height >= 22 and 3 or (height >= 15 and 2 or 0)
  local max_last = math.max(first + #shortcuts - 1, height - bottom_reserve)
  local last = math.min(max_last, math.max(first + #shortcuts - 1, math.floor(height * 0.81)))
  local indent = width >= 30 and (" "):rep(math.min(6, math.floor(width * 0.12))) or ""
  local plain = width < 26 or vim.env.NVIM_PLAIN_ICONS == "1"
  local target_right = math.max(20, width - #indent)
  for i, shortcut in ipairs(shortcuts) do
    local y = first + math.floor((i - 1) * (last - first) / (#shortcuts - 1) + 0.5)
    if rows[y] then
      local key, icon, label, action = unpack(shortcut)
      rows[y].key, rows[y].action = key, action
      local prefix = indent .. (plain and "" or icon .. "  ")
      local key_tag = "[" .. key .. "]"
      put(y, prefix, blue)
      put(y, label, "SnacksDashboardDesc")
      local space = math.max(1, target_right - vim.api.nvim_strwidth(prefix) - #label - #key_tag)
      put(y, (" "):rep(space) .. key_tag, blue)
    end
  end

  local count, details = stats()
  local footer = count .. details
  if vim.api.nvim_strwidth(footer) > width then
    footer = startup_ms and ("%s · %.1f ms"):format(count, startup_ms) or count
  end
  if height >= 22 then
    local footer_row = math.min(height - 2, math.max(last + 2, math.floor(height * 0.91)))
    if footer_row > last then
      put(footer_row, centered(footer, width), blue)
    end
    if height - 1 > footer_row then
      put(height - 1, ("─"):rep(width), "Comment")
    end
    local motto = width >= 36 and "E N T R O P Y   A L W A Y S   W I N S" or "ENTROPY ALWAYS WINS"
    if height > footer_row then
      put(height, centered(motto, width), cyan)
    end
  elseif height >= 15 and height > last + 1 then
    put(math.min(height, last + 2), centered(footer, width), blue)
  end
  return rows
end

local function image_sections(dashboard, layout)
  local api, buf = vim.api, dashboard.buf
  local width, height = layout.cols, layout.rows
  local function x(pixel) return math.floor((pixel - 196) * width / 1280) end
  local function y(pixel) return math.floor((pixel - 82) * height / 768) + 1 end
  dashboard.opts.width = width
  api.nvim_buf_clear_namespace(buf, namespace, 0, -1)
  local rows = {}
  for i = 1, height do
    rows[i] = { text = (" "):rep(width) }
  end
  local menu_y = { 371, 416, 462, 507, 553, 598, 644, 690 }
  for i, shortcut in ipairs(shortcuts) do
    local key, _, label, action = unpack(shortcut)
    local text = label .. " [" .. key .. "]"
    local lead = x(938)
    local row_idx = y(menu_y[i])
    rows[row_idx] = {
      text = (" "):rep(lead) .. text .. (" "):rep(math.max(0, width - lead - #text)),
      key = key,
      action = action,
    }
  end

  local stats_row = math.min(height, y(762))
  local count, details = stats()
  local slot_width = math.max(1, math.floor(298 * width / 1280))
  if vim.api.nvim_strwidth(count .. details) > slot_width then
    details = startup_ms and (" · %.0f ms"):format(startup_ms) or ""
  end
  if vim.api.nvim_strwidth(count .. details) > slot_width then
    details = ""
  end
  local total_w = vim.api.nvim_strwidth(count .. details)
  local stats_col = math.max(0, math.min(width - total_w, x(1169) - math.floor(total_w / 2)))
  rows[stats_row].text = {
    { (" "):rep(stats_col) }, { count, "DashboardStatsCount" }, { details, "DashboardStatsDetails" },
  }

  api.nvim_create_autocmd("User", {
    pattern = "SnacksDashboardUpdatePost",
    group = dashboard.augroup,
    once = true,
    callback = function()
      local col = math.floor(dashboard.col)
      image.draw(buf, dashboard.row, col, layout, stats_row, stats_col)
      local focused_row = vim.api.nvim_win_get_cursor(dashboard.win)[1]
      vim.api.nvim_create_autocmd("CursorMoved", {
        group = dashboard.augroup,
        buffer = buf,
        callback = function()
          local row = vim.api.nvim_win_get_cursor(dashboard.win)[1]
          if row == focused_row then return end
          focused_row = row
          api.nvim_buf_clear_namespace(buf, namespace, 0, -1)
          api.nvim_buf_set_extmark(buf, namespace, row - 1, 0, {
            virt_text = { { "›", "DashboardStatsCount" } },
            virt_text_win_col = col + x(935),
            priority = 200,
          })
        end,
      })
      vim.keymap.set("n", "<LeftMouse>", function()
        local mouse = vim.fn.getmousepos()
        if mouse.winid ~= dashboard.win or mouse.wincol <= col + x(951) or mouse.wincol > col + x(1390) then
          return
        end
        local item = rows[mouse.line - dashboard.row]
        if item and item.action then dashboard:action(item.action) end
      end, { buffer = buf, nowait = true, desc = "Dashboard action" })
    end,
  })
  return rows
end

local function sections(dashboard)
  image = image or require("core.dashboard_image")
  vim.wo[dashboard.win][0].scrolloff = 0
  vim.api.nvim_clear_autocmds({ group = dashboard.augroup, buffer = dashboard.buf, event = "CursorMoved" })
  vim.api.nvim_create_autocmd("User", {
    group = dashboard.augroup,
    pattern = "SnacksDashboardUpdatePost",
    once = true,
    callback = function()
      vim.api.nvim_win_call(dashboard.win, function()
        local view = vim.fn.winsaveview()
        view.topline, view.leftcol = 1, 0
        vim.fn.winrestview(view)
      end)
    end,
  })
  local layout = image.layout(dashboard.win)
  if layout then
    return image_sections(dashboard, layout)
  end
  if image.reset(dashboard.buf) then
    pcall(vim.keymap.del, "n", "<LeftMouse>", { buffer = dashboard.buf })
  end
  return text_sections(dashboard)
end

M.opts = { enabled = vim.fn.argc(-1) == 0, sections = sections }

function M.init()
  local saved_cmdheight, saved_ruler
  local chrome_hidden = false
  local chrome_pending = false

  local function sync_chrome(win, buf)
    if chrome_pending or not vim.api.nvim_win_is_valid(win) or not vim.api.nvim_buf_is_valid(buf) then
      return
    end
    if vim.api.nvim_win_get_config(win).relative ~= "" or vim.api.nvim_get_current_buf() ~= buf then
      return
    end
    local want_hidden = image ~= nil and image.layout(win) ~= nil
    if want_hidden and not chrome_hidden then
      saved_cmdheight, saved_ruler = vim.o.cmdheight, vim.o.ruler
      vim.o.cmdheight, vim.o.ruler = 0, false
      chrome_hidden = true
      chrome_pending = true
      vim.schedule(function()
        chrome_pending = false
        if vim.api.nvim_buf_is_valid(buf) and vim.api.nvim_get_current_buf() == buf then
          Snacks.dashboard.update()
        end
      end)
    elseif not want_hidden and chrome_hidden then
      if vim.o.cmdheight == 0 and saved_cmdheight ~= nil then vim.o.cmdheight = saved_cmdheight end
      if not vim.o.ruler and saved_ruler ~= nil then vim.o.ruler = saved_ruler end
      chrome_hidden = false
    end
  end

  local function restore_chrome()
    if not chrome_hidden then return end
    if vim.o.cmdheight == 0 and saved_cmdheight ~= nil then vim.o.cmdheight = saved_cmdheight end
    if not vim.o.ruler and saved_ruler ~= nil then vim.o.ruler = saved_ruler end
    chrome_hidden = false
  end

  vim.api.nvim_create_autocmd("User", {
    pattern = "SnacksDashboardOpened",
    callback = function()
      local win, buf = vim.api.nvim_get_current_win(), vim.api.nvim_get_current_buf()
      if vim.api.nvim_win_get_config(win).relative ~= "" then return end
      sync_chrome(win, buf)
      local group = vim.api.nvim_create_augroup("DashboardChrome" .. buf, { clear = true })
      vim.api.nvim_create_autocmd("User", {
        group = group,
        pattern = "SnacksDashboardUpdatePost",
        callback = function()
          sync_chrome(vim.fn.bufwinid(buf), buf)
        end,
      })
      vim.api.nvim_create_autocmd("BufEnter", {
        group = group,
        buffer = buf,
        callback = function()
          sync_chrome(vim.api.nvim_get_current_win(), buf)
        end,
      })
      vim.api.nvim_create_autocmd("BufLeave", {
        group = group,
        buffer = buf,
        callback = function()
          vim.schedule(function()
            local current = vim.api.nvim_get_current_win()
            if vim.api.nvim_win_get_buf(current) ~= buf and vim.api.nvim_win_get_config(current).relative == "" then
              restore_chrome()
            end
          end)
        end,
      })
      vim.api.nvim_create_autocmd({ "BufWipeout", "BufDelete" }, {
        group = group,
        buffer = buf,
        once = true,
        callback = function()
          restore_chrome()
          pcall(vim.api.nvim_del_augroup_by_id, group)
        end,
      })
    end,
  })
  local function highlights()
    vim.api.nvim_set_hl(0, "SnacksDashboardNormal", { fg = "#a9c2e7", bg = "#0f1218" })
    vim.api.nvim_set_hl(0, "DashboardStatsCount", { fg = "#a4eff5" })
    vim.api.nvim_set_hl(0, "DashboardStatsDetails", { fg = "#a9c2e7" })
  end
  highlights()
  vim.api.nvim_create_autocmd("ColorScheme", {
    callback = function()
      highlights()
      installed = {}
      local dashboard = package.loaded["snacks.dashboard"]
      if dashboard then vim.schedule(dashboard.update) end
    end,
  })
  vim.api.nvim_create_autocmd("VimEnter", {
    once = true,
    callback = function()
      if vim.v.starttime then
        local seconds, microseconds = vim.uv.gettimeofday()
        startup_ms = (seconds * 1e6 + microseconds - vim.v.starttime / 1e3) / 1e3
      else
        startup_ms = (vim.uv.hrtime() - dashboard_start) / 1e6
      end

      local dashboard = package.loaded["snacks.dashboard"]
      if dashboard then
        vim.schedule(dashboard.update)
      end
    end,
  })
end

return M

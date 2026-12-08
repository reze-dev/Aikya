local M = {}

local force_scope
local last_scope
local active_scope

local function project_root(file, cwd)
  return require("core.project").git_root(file)
    or vim.fs.root(file, { "go.work", "go.mod", "Cargo.toml", "pyproject.toml", "CMakeLists.txt" })
    or cwd
end

local function scope(bufnr)
  if force_scope and not bufnr then
    return force_scope
  end

  local current = vim.api.nvim_get_current_buf()
  bufnr = bufnr or current
  local cached = vim.b[bufnr].harpoon_scope
  local cwd = bufnr ~= current and cached and cached.cwd or vim.fn.getcwd()
  local file = vim.api.nvim_buf_get_name(bufnr)
  if vim.bo[bufnr].buftype == "terminal" then
    local terminal = vim.b[bufnr].snacks_terminal
    if not terminal or not terminal.cwd then return last_scope or cwd end
    file = terminal.cwd
  elseif vim.bo[bufnr].filetype == "oil" and package.loaded.oil then
    local directory = package.loaded.oil.get_current_dir(bufnr)
    if not directory then return last_scope or cwd end
    file = directory
  elseif vim.bo[bufnr].buftype ~= "" or file:match("^%w[%w+.-]*://") then
    return last_scope or cwd
  end
  if file == "" then
    return cwd
  end

  if not cached or cached.file ~= file or cached.cwd ~= cwd then
    cached = { file = file, cwd = cwd, root = project_root(file, cwd) }
    vim.b[bufnr].harpoon_scope = cached
  end
  if bufnr == current then
    last_scope = cached.root
  end
  return cached.root
end

local function resolve(root, path)
  if vim.fn.isabsolutepath(path) == 1 then
    return vim.fs.normalize(path)
  end
  return vim.fs.normalize(vim.fs.joinpath(root, path))
end

local function available(file)
  if vim.uv.fs_stat(file) then return true end
  local buf = vim.fn.bufnr(file)
  if buf > 0 and vim.api.nvim_buf_is_loaded(buf) and vim.bo[buf].modified then return true, buf end
  return false
end

local function refresh_buffer_index(bufnr, root, list)
  if not vim.api.nvim_buf_is_valid(bufnr) or vim.bo[bufnr].buftype ~= "" then
    return
  end
  local name = vim.api.nvim_buf_get_name(bufnr)
  if name == "" then
    vim.b[bufnr].ide_harpoon_index = nil
    return
  end
  local normalized = vim.fs.normalize(name)
  for index = 1, list:length() do
    local item = list:get(index)
    if item and resolve(root, item.value) == normalized then
      vim.b[bufnr].ide_harpoon_index = index
      return
    end
  end
  vim.b[bufnr].ide_harpoon_index = nil
end

local function refresh_project_indices(root, list)
  for _, bufnr in ipairs(vim.api.nvim_list_bufs()) do
    if vim.api.nvim_buf_is_loaded(bufnr) and vim.bo[bufnr].buftype == ""
      and scope(bufnr) == root then
      refresh_buffer_index(bufnr, root, list)
    end
  end
  local lualine = package.loaded.lualine
  if lualine then
    lualine.refresh({ place = { "statusline" } })
  end
end

local function activate(harpoon, root)
  if active_scope ~= root then
    local previous = force_scope
    force_scope = root
    -- Harpoon 2 loads the on-disk data for the current key in setup().
    harpoon:setup()
    active_scope = root
    force_scope = previous
  end
end

function M.list()
  local harpoon = require("harpoon")
  activate(harpoon, scope())
  return harpoon:list()
end

function M.index(bufnr)
  return vim.b[bufnr or vim.api.nvim_get_current_buf()].ide_harpoon_index
end

function M.step(direction)
  local list = M.list()
  local root = scope()
  local limit = list:length()
  local current = M.index() or (direction > 0 and 0 or limit + 1)
  local last = direction > 0 and limit or 1
  for index = current + direction, last, direction do
    local item = list:get(index)
    if item and available(resolve(root, item.value)) then
      list:select(index)
      return
    end
  end
end

local function reconcile(harpoon, actions)
  local changes = {}
  local roots = {}
  for _, action in ipairs(actions) do
    local src = action.src_url or action.url
    local dest = action.dest_url
    if (action.type == "move" or action.type == "delete") and src and vim.startswith(src, "oil://") then
      src = vim.fs.normalize(src:sub(7))
      changes[#changes + 1] = {
        src = src,
        dest = dest and vim.startswith(dest, "oil://") and vim.fs.normalize(dest:sub(7)) or nil,
        directory = action.entry_type == "directory",
      }
      roots[project_root(src, vim.fn.getcwd())] = true
    end
  end
  if #changes == 0 then
    return
  end
  local original_root = scope()
  roots[original_root] = true
  for root in pairs(roots) do
    force_scope = root
    activate(harpoon, root)
    local list = harpoon:list()
    local updated = false
    for _, change in ipairs(changes) do
      for index = 1, list:length() do
        local item = list:get(index)
        local path = item and resolve(root, item.value)
        local suffix = path and change.directory and vim.fs.relpath(change.src, path)
        if path and (path == change.src or suffix) then
          if change.dest then
            local target = suffix and suffix ~= "." and vim.fs.joinpath(change.dest, suffix) or change.dest
            local value = vim.fs.relpath(root, target) or target
            list:replace_at(index, { value = value, context = item.context })
          else
            list:remove_at(index)
          end
          updated = true
        end
      end
    end
    if updated then
      harpoon:sync()
    end
    force_scope = nil
  end
  activate(harpoon, original_root)
end

function M.setup()
  local harpoon = require("harpoon")
  local select_file = require("harpoon.config").get_default_config().default.select
  harpoon:setup({
    settings = { key = scope, sync_on_ui_close = true },
    default = {
      get_root_dir = scope,
      select = function(item, list, opts)
        local file = resolve(scope(), item.value)
        if available(file) then
          select_file({ value = file, context = item.context }, list, opts)
        else
          vim.notify("Harpoon file is missing: " .. file, vim.log.levels.WARN)
        end
      end,
    },
  })

  active_scope = scope()
  local pending = {}
  local function on_list_change()
    local scheduled = next(pending) ~= nil
    pending[scope()] = harpoon:list()
    if not scheduled then
      vim.schedule(function()
        local updates = pending
        pending = {}
        for root, list in pairs(updates) do
          refresh_project_indices(root, list)
        end
      end)
    end
  end
  harpoon:extend({
    ADD = on_list_change,
    REMOVE = on_list_change,
    REORDER = on_list_change,
    LIST_CHANGE = on_list_change,
    REPLACE = on_list_change,
    UI_CREATE = function(cx)
      vim.keymap.set("n", "<C-v>", function()
        harpoon.ui:select_menu_item({ vsplit = true })
      end, { buf = cx.bufnr, desc = "Harpoon: open in vsplit" })
      vim.keymap.set("n", "<C-s>", function()
        harpoon.ui:select_menu_item({ split = true })
      end, { buf = cx.bufnr, desc = "Harpoon: open in hsplit" })
      vim.keymap.set("n", "<C-t>", function()
        harpoon.ui:select_menu_item({ tabedit = true })
      end, { buf = cx.bufnr, desc = "Harpoon: open in tab" })
    end,
  })

  local group = vim.api.nvim_create_augroup("HarpoonProjects", { clear = true })
  vim.api.nvim_create_autocmd("DirChanged", {
    group = group,
    callback = function()
      last_scope = nil
      local root = scope()
      activate(harpoon, root)
      refresh_project_indices(root, harpoon:list())
    end,
  })
  vim.api.nvim_create_autocmd({ "BufEnter", "BufFilePost" }, {
    group = group,
    callback = function(ev)
      if ev.buf ~= vim.api.nvim_get_current_buf() then
        vim.b[ev.buf].ide_harpoon_index = nil
        return
      end
      local root = scope()
      activate(harpoon, root)
      refresh_buffer_index(ev.buf, root, harpoon:list())
    end,
  })
  vim.api.nvim_create_autocmd("User", {
    group = group,
    pattern = "OilActionsPost",
    callback = function(ev)
      if not ev.data.err then
        reconcile(harpoon, ev.data.actions)
      end
    end,
  })
  refresh_project_indices(active_scope, harpoon:list())
end

function M.pick()
  local list = M.list()
  local root = scope()
  local items = {}
  for index = 1, list:length() do
    local item = list:get(index)
    local file = item and resolve(root, item.value)
    local exists, buf
    if file then exists, buf = available(file) end
    if exists then
      local pos = item.context and item.context.row and { item.context.row, item.context.col or 0 } or nil
      items[#items + 1] = {
        text = string.format("[%d] %s", index, item.value),
        file = file,
        buf = buf,
        pos = pos,
      }
    end
  end
  return Snacks.picker({ source = "harpoon", title = "Harpoon", items = items })
end

return M

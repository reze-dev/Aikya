local function check()
  local base = vim.env.NVIM_SMOKE_ROOT
  local root = base .. "/project"
  local other = base .. "/other"
  local function edit(path)
    vim.cmd.edit(vim.fn.fnameescape(path))
  end

  local harpoon = require("core.harpoon")
  if vim.env.NVIM_SMOKE_RESTART == "1" then
    require("core.pack").load({ "harpoon", "lualine.nvim" })
    vim.cmd.cd(vim.fn.fnameescape(root))
    require("persistence").load()
    local restored = {}
    for _, win in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
      restored[vim.api.nvim_buf_get_name(vim.api.nvim_win_get_buf(win))] = true
    end
    assert(restored[root .. "/moved/two.txt"] and restored[root .. "/moved/renamed.txt"], "Project session did not restore both file splits")
    local project_list = harpoon.list()
    assert(project_list:get(1).value == "moved/two.txt" and project_list:get(2).value == "moved/renamed.txt",
      "Reordered project marks did not persist")
    edit(other .. "/other.txt")
    local list = harpoon.list()
    assert(list:length() == 1 and list:get(1).value == "other.txt", "Second project's marks did not persist")
    return
  end

  local watched = base .. "/autoread.txt"
  vim.fn.writefile({ "before" }, watched)
  edit(watched)
  local watched_buf = vim.api.nvim_get_current_buf()
  vim.cmd.enew()
  vim.fn.writefile({ "changed externally" }, watched)
  assert(vim.wait(5000, function()
    return vim.api.nvim_buf_get_lines(watched_buf, 0, 1, false)[1] == "changed externally"
  end), "Native autoread did not reload the hidden buffer")
  assert(vim.api.nvim_get_current_buf() ~= watched_buf, "Native autoread changed the active buffer")
  vim.api.nvim_buf_delete(watched_buf, {})

  local picker = Snacks.picker.files({ cwd = root })
  assert(vim.wait(5000, function() return not picker:is_active() and picker:count() >= 2 end), "Picker did not discover project files")
  local picked
  for index, item in ipairs(picker:items()) do
    if Snacks.picker.util.path(item) == root .. "/sub/one.txt" then
      picked = index
      break
    end
  end
  picker.list:move(assert(picked, "Picker did not find sub/one.txt"), true)
  picker:action("confirm")
  assert(vim.wait(5000, function()
    return vim.api.nvim_buf_get_name(0) == root .. "/sub/one.txt"
  end), "Picker did not open the discovered file")
  require("core.pack").load({ "harpoon", "lualine.nvim" })
  local sample = dofile(vim.env.NVIM_SMOKE_CONFIG .. "/scripts/statusline-sample.lua")
  local list = harpoon.list()
  local first = vim.api.nvim_get_current_buf()
  list:add()
  assert(list:get(1).value == "sub/one.txt", vim.inspect(list:get(1)))
  edit(root .. "/sub/two.txt")
  local second = vim.api.nvim_get_current_buf()
  list:add()
  list:select(1)
  assert(vim.api.nvim_buf_get_name(0) == root .. "/sub/one.txt")
  local next_mark = assert(vim.fn.maparg("]h", "n", false, true).callback)
  local previous_mark = assert(vim.fn.maparg("[h", "n", false, true).callback)
  next_mark()
  assert(vim.api.nvim_get_current_buf() == second, "Next mark did not advance from the directly selected file")
  previous_mark()
  assert(vim.api.nvim_get_current_buf() == first, "Previous mark did not follow the current buffer")

  assert(vim.wait(5000, function()
    return vim.b.gitsigns_head and vim.b.gitsigns_head ~= ""
  end), "Gitsigns did not attach to the fixture")
  vim.api.nvim_buf_set_lines(0, 0, 1, false, { "changed fixture" })
  vim.cmd.write()
  assert(vim.wait(5000, function()
    local status = vim.b.gitsigns_status_dict
    return status and status.changed == 1
  end), "Git hunk did not update")

  sample("Git hunk update")
  local branch = vim.system({ "git", "branch", "--show-current" }, { cwd = root, text = true }):wait()
  assert(branch.code == 0 and vim.trim(branch.stdout) == vim.b.gitsigns_head, "Git branch badge has the wrong branch")
  assert(vim.wait(3000, function()
    return vim.api.nvim_eval_statusline(vim.o.statusline, { winid = vim.api.nvim_get_current_win() }).str
      :find(vim.b.gitsigns_head, 1, true)
  end), "Statusline did not render the Git branch")

  local function git_key(key)
    return assert(vim.fn.maparg("<leader>g" .. key, "n", false, true).callback)()
  end
  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  git_key("p")
  local preview
  assert(vim.wait(5000, function()
    preview = vim.iter(vim.api.nvim_list_wins()):find(function(win)
      local config = vim.api.nvim_win_get_config(win)
      if config.relative == "" then return false end
      local lines = vim.api.nvim_buf_get_lines(vim.api.nvim_win_get_buf(win), 0, -1, false)
      return table.concat(lines, "\n"):find("changed fixture", 1, true)
    end)
    return preview ~= nil
  end), "Git hunk preview did not show the changed line")
  vim.api.nvim_win_close(preview, true)

  local original_cwd = vim.fn.getcwd()
  vim.cmd.cd(vim.fn.fnameescape(other))
  for _, mapping in ipairs({ { "<leader>gt", "sub/one.txt" }, { "<leader>gc", "fixture" }, { "<leader>gH", "fixture" } }) do
    local open_picker = assert(vim.fn.maparg(mapping[1], "n", false, true).callback)
    local git_picker = assert(open_picker(), "Git picker did not open")
    assert(vim.wait(5000, function()
      return not git_picker:is_active() and vim.iter(git_picker:items()):any(function(item)
        return (item.text or ""):find(mapping[2], 1, true) ~= nil
          or (item.file or ""):find(mapping[2], 1, true) ~= nil
      end)
    end), mapping[1] .. " did not read the active file's repository")
    if mapping[1] ~= "<leader>gt" then
      git_picker:action("confirm")
      assert(git_picker.opts.actions.confirm == "focus_preview" and not git_picker.closed,
        "Confirming a history item did not use the preview action")
    end
    git_picker:close()
  end
  assert(vim.fn.getcwd() == other, "Opening a Git picker changed Neovim's working directory")
  assert(vim.fn.readfile(root .. "/sub/one.txt")[1] == "changed fixture", "Reviewing history changed the working file")
  vim.cmd.cd(vim.fn.fnameescape(original_cwd))
  local stage = assert(vim.fn.maparg("<leader>gs", "n", false, true).callback)
  local function index_changed()
    local result = vim.system({ "git", "diff", "--cached", "--name-only" }, { cwd = root, text = true }):wait()
    return result.code == 0 and result.stdout:find("sub/one.txt", 1, true) ~= nil
  end
  stage()
  assert(vim.wait(5000, function()
    local signs = vim.b.gitsigns_status_dict
    return index_changed() and signs and signs.changed == 0
  end, 30), "Stage hunk did not update the Git index")
  stage()
  assert(vim.wait(5000, function() return not index_changed() end, 30), "Toggling the staged hunk did not unstage it")
  assert(vim.wait(5000, function() return vim.b.gitsigns_status_dict.changed == 1 end), "Unstaged hunk did not return")
  git_key("r")
  assert(vim.wait(5000, function() return vim.api.nvim_get_current_line() == "fixture" end),
    "Reset hunk did not restore the index contents")
  vim.cmd.write()
  vim.api.nvim_buf_set_lines(0, 1, 1, false, {
    "<<<<<<< HEAD", "ours", "=======", "theirs", ">>>>>>> topic",
    "<<<<<<< HEAD", "ours again", "=======", "theirs again", ">>>>>>> topic",
  })
  vim.api.nvim_win_set_cursor(0, { 1, 0 })
  local next_conflict = assert(vim.fn.maparg("]x", "n", false, true).callback)
  next_conflict()
  assert(vim.fn.line(".") == 2)
  next_conflict()
  assert(vim.fn.line(".") == 7)
  assert(vim.fn.maparg("[x", "n", false, true).callback)()
  assert(vim.fn.line(".") == 2, "Previous-conflict mapping landed on the wrong marker")
  vim.cmd.edit({ bang = true })
  sample("loaded buffer switching", function(index)
    vim.api.nvim_set_current_buf(index % 2 == 0 and first or second)
  end)

  vim.cmd.Oil()
  assert(vim.wait(5000, function() return vim.bo.modifiable and vim.api.nvim_buf_line_count(0) >= 2 end), "Oil did not render")
  local row
  for i, line in ipairs(vim.api.nvim_buf_get_lines(0, 0, -1, false)) do
    if line:find("one.txt", 1, true) then
      row = i
      vim.api.nvim_buf_set_lines(0, i - 1, i, false, { (line:gsub("one%.txt", "renamed.txt")) })
      break
    end
  end
  assert(row, "Oil did not list one.txt")
  vim.cmd.write()
  assert(vim.wait(5000, function()
    return vim.uv.fs_stat(root .. "/sub/renamed.txt") ~= nil and list:get(1).value == "sub/renamed.txt"
  end), "Oil rename did not reconcile Harpoon")
  local changes = vim.system({ "git", "status", "--porcelain" }, { cwd = root, text = true }):wait()
  assert(changes.code == 0 and changes.stdout:find("sub/one.txt", 1, true)
    and changes.stdout:find("sub/renamed.txt", 1, true), changes.stdout)
  list:select(1)
  assert(vim.api.nvim_buf_get_name(0) == root .. "/sub/renamed.txt")

  edit(other .. "/other.txt")
  local second_list = harpoon.list()
  assert(second_list:length() == 0)
  second_list:add()
  assert(vim.wait(3000, function() return harpoon.index() == 1 end), "Second project's mark index was not published")
  assert(harpoon.index(second) == 2, "Marking a file erased the cached index in another project")
  edit(root .. "/sub/two.txt")
  assert(harpoon.list() == list and list:length() == 2)

  vim.cmd.Oil()
  local oil_tab = vim.api.nvim_get_current_tabpage()
  vim.cmd.tabnew()
  edit(other .. "/other.txt")
  assert(harpoon.list() == second_list)
  vim.api.nvim_set_current_tabpage(oil_tab)
  assert(harpoon.list() == list, "Oil did not use its own project's Harpoon list after a tab switch")
  vim.cmd.tabonly()
  edit(root .. "/sub/two.txt")

  local original_theme = require("base46").current_theme
  local switch_to = original_theme == "onedark" and "rosepine" or "onedark"
  local original = vim.api.nvim_get_hl(0, { name = "lualine_c_normal", link = false })
  vim.cmd.colorscheme("base46-" .. switch_to)
  local new = vim.api.nvim_get_hl(0, { name = "lualine_c_normal", link = false })
  assert(original.bg and new.bg and original.bg ~= new.bg, vim.inspect({ original, new }))

  edit(other .. "/other.txt")
  local terminal = Snacks.terminal.open({ "pwd" }, { cwd = root, interactive = false })
  assert(harpoon.list() == list, "The project terminal inherited another project's Harpoon list")
  assert(vim.wait(3000, function()
    return table.concat(vim.api.nvim_buf_get_lines(terminal.buf, 0, -1, false), "\n"):find(root, 1, true) ~= nil
  end), "Terminal did not report its project directory")
  terminal:close()
  local horizontal = assert(vim.fn.maparg("<leader>th", "n", false, true).callback)
  local vertical = assert(vim.fn.maparg("<leader>tv", "n", false, true).callback)
  local float = assert(vim.fn.maparg("<C-_>", "n", false, true).callback)
  local function check_terminal_keys()
    local escape = vim.fn.maparg("<Esc><Esc>", "t", false, true)
    assert(escape.buffer == 0 and escape.desc == "Exit terminal mode", "Terminal did not use the shared Escape mapping")
    local single = vim.fn.maparg("<Esc>", "t", false, true)
    assert(single.desc ~= "Double escape to normal mode", "Snacks installed a competing Escape mapping")
    for _, key in ipairs({ "<C-h>", "<C-j>", "<C-k>", "<C-l>" }) do
      assert(vim.fn.maparg(key, "t") == "", "Terminal intercepted shell key " .. key)
    end
  end
  edit(root .. "/sub/two.txt")
  horizontal()
  local shell = vim.api.nvim_get_current_buf()
  local shell_job = vim.b[shell].terminal_job_id
  assert(vim.b[shell].snacks_terminal.cwd == root)
  assert(vim.fn.winlayout()[1] == "col", "Horizontal terminal did not split the editor horizontally")
  check_terminal_keys()
  assert(require("core.project").root() == root, "Terminal lost its project root")
  vertical()
  local vertical_buf = vim.api.nvim_get_current_buf()
  assert(vertical_buf ~= shell and vim.b[vertical_buf].snacks_terminal.cwd == root)
  assert(vim.fn.winlayout()[1] == "row", "Vertical terminal did not split the editor vertically")
  check_terminal_keys()
  vertical()
  assert(vim.fn.bufwinid(vertical_buf) == -1)
  float()
  local float_buf = vim.api.nvim_get_current_buf()
  assert(vim.api.nvim_win_get_config(0).relative ~= "" and vim.b[float_buf].snacks_terminal.cwd == root)
  check_terminal_keys()
  float()
  assert(vim.fn.bufwinid(float_buf) == -1)
  horizontal()
  assert(vim.fn.bufwinid(shell) == -1)
  edit(other .. "/other.txt")
  horizontal()
  local other_shell = vim.api.nvim_get_current_buf()
  assert(other_shell ~= shell and vim.b[other_shell].snacks_terminal.cwd == other)
  horizontal()
  edit(root .. "/sub/two.txt")
  horizontal()
  assert(vim.api.nvim_get_current_buf() == shell and vim.b[shell].terminal_job_id == shell_job,
    "Returning to the first project did not reopen its existing shell")
  horizontal()
  edit(root .. "/sub/two.txt")
  local menu = require("harpoon").ui
  menu:toggle_quick_menu(list)
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "sub/two.txt", "sub/renamed.txt" })
  vim.cmd.write()
  assert(vim.wait(3000, function()
    return harpoon.index(second) == 1 and list:get(2).value == "sub/renamed.txt"
  end), "Saving the Harpoon menu did not reorder marks and refresh their indices")

  vim.cmd.Oil(vim.fn.fnameescape(root))
  local directory_row
  assert(vim.wait(5000, function()
    if not vim.bo.modifiable then return false end
    for i, line in ipairs(vim.api.nvim_buf_get_lines(0, 0, -1, false)) do
      if line:match("sub/%s*$") then
        directory_row = i
        return true
      end
    end
  end), "Oil did not list the subdirectory")
  local directory_line = vim.api.nvim_buf_get_lines(0, directory_row - 1, directory_row, false)[1]
  vim.api.nvim_buf_set_lines(0, directory_row - 1, directory_row, false, { (directory_line:gsub("sub/", "moved/")) })
  vim.cmd.write()
  assert(vim.wait(5000, function()
    return vim.uv.fs_stat(root .. "/moved/two.txt")
      and list:get(1).value == "moved/two.txt" and list:get(2).value == "moved/renamed.txt"
  end), "Oil directory rename did not reconcile both descendant marks")
  list:select(1)
  assert(vim.api.nvim_buf_get_name(0) == root .. "/moved/two.txt")
  assert(harpoon.index() == 1, "Moved file lost its Harpoon statusline index")

  vim.cmd.Oil()
  local oil = require("oil")
  local oil_buf = vim.api.nvim_get_current_buf()
  local function find_entry(name)
    for row = 1, vim.api.nvim_buf_line_count(oil_buf) do
      local entry = oil.get_entry_on_line(oil_buf, row)
      if entry and entry.name == name then return row end
    end
  end
  local source_row
  assert(vim.wait(5000, function()
    source_row = find_entry("two.txt")
    return source_row ~= nil and vim.bo[oil_buf].modifiable
  end), "Oil did not render the file to copy")
  local source_line = vim.api.nvim_buf_get_lines(oil_buf, source_row - 1, source_row, false)[1]
  vim.api.nvim_buf_set_lines(oil_buf, -1, -1, false, {
    (source_line:gsub("two%.txt", "copied.txt")),
    "new-directory/",
    ".new-file",
  })
  vim.cmd.write()
  local moved = root .. "/moved/"
  assert(vim.wait(5000, function()
    return vim.uv.fs_stat(moved .. "copied.txt") and vim.uv.fs_stat(moved .. ".new-file")
      and vim.fn.isdirectory(moved .. "new-directory") == 1 and find_entry(".new-file") and vim.bo[oil_buf].modifiable
  end), "Oil did not apply the copy and creation")
  assert(vim.deep_equal(vim.fn.readfile(moved .. "two.txt"), vim.fn.readfile(moved .. "copied.txt")))
  assert(list:length() == 2 and list:get(1).value == "moved/two.txt", "Copy changed the source mark")
  local function activate_oil_key(key)
    assert(vim.fn.maparg(key, "n", false, true).callback)()
  end
  activate_oil_key("g.")
  assert(vim.wait(5000, function() return not find_entry(".new-file") end), "Oil kept hidden files visible")
  activate_oil_key("g.")
  assert(vim.wait(5000, function() return find_entry(".new-file") ~= nil end), "Oil did not show hidden files again")

  vim.api.nvim_win_set_cursor(0, { assert(find_entry("copied.txt")), 0 })
  activate_oil_key("<C-p>")
  local function preview_window()
    return vim.iter(vim.api.nvim_list_wins()):find(function(win)
      return vim.wo[win].previewwindow
    end)
  end
  local function preview_open()
    return preview_window() ~= nil
  end
  assert(vim.wait(5000, function()
    local win = preview_window()
    return win and vim.deep_equal(vim.api.nvim_buf_get_lines(vim.api.nvim_win_get_buf(win), 0, -1, false),
      vim.fn.readfile(moved .. "copied.txt"))
  end), "Oil did not preview the copied file's contents")
  activate_oil_key("<C-p>")
  assert(vim.wait(5000, function() return not preview_open() end), "Oil did not close the preview")
  for _, split in ipairs({ { "<C-s>", "col" }, { "<C-v>", "row" } }) do
    vim.api.nvim_win_set_cursor(0, { assert(find_entry("copied.txt")), 0 })
    activate_oil_key(split[1])
    assert(vim.wait(5000, function()
      return vim.api.nvim_buf_get_name(0) == moved .. "copied.txt" and vim.fn.winlayout()[1] == split[2]
    end), "Oil did not open the copied file in a split")
    vim.cmd.close()
    assert(vim.api.nvim_get_current_buf() == oil_buf, "Closing the split did not return to Oil")
  end
  if vim.uv.os_uname().sysname == "Linux" then
    assert(vim.uv.fs_symlink("copied.txt", moved .. "linked.txt"))
    activate_oil_key("<C-r>")
    assert(vim.wait(5000, function()
      local row = find_entry("linked.txt")
      return row and oil.get_entry_on_line(oil_buf, row).type == "link"
    end), "Oil did not identify a relative symbolic link")
  end
  list:select(1)
  local disposable = root .. "/moved/marked-for-trash.txt"
  if vim.uv.os_uname().sysname == "Linux" then
    vim.fn.writefile({ "disposable fixture" }, disposable)
    edit(disposable)
    local disposable_buf = vim.api.nvim_get_current_buf()
    list:add()
    assert(vim.wait(3000, function() return harpoon.index(disposable_buf) == 3 end))
    vim.cmd.Oil()
    local row_to_remove
    assert(vim.wait(5000, function()
      if not vim.bo.modifiable then return false end
      for i, line in ipairs(vim.api.nvim_buf_get_lines(0, 0, -1, false)) do
        if line:match("marked%-for%-trash%.txt%s*$") then
          row_to_remove = i
          return true
        end
      end
    end), "Oil did not list the marked file")
    vim.api.nvim_buf_set_lines(0, row_to_remove - 1, row_to_remove, false, {})
    local function confirm_delete(key)
      vim.cmd.write()
      assert(vim.wait(5000, function() return vim.bo.filetype == "oil_preview" end), "Oil skipped delete confirmation")
      assert(vim.fn.maparg(key, "n", false, true).callback)()
    end
    confirm_delete("n")
    assert(vim.uv.fs_stat(disposable) and list:get(3), "Canceling deletion removed the file or its mark")
    confirm_delete("y")
    assert(vim.wait(5000, function()
      return not vim.uv.fs_stat(disposable) and not list:get(3)
        and (not vim.api.nvim_buf_is_valid(disposable_buf) or harpoon.index(disposable_buf) == nil)
    end), "Oil trash did not clear the file's Harpoon mark and cached index")
    local trash = vim.env.XDG_DATA_HOME .. "/Trash/files"
    local restored
    for name in vim.fs.dir(trash) do
      if vim.startswith(name, "marked-for-trash.txt-") then
        restored = vim.fn.readfile(vim.fs.joinpath(trash, name))[1]
        break
      end
    end
    assert(restored == "disposable fixture", "Oil did not preserve the file in the isolated fixture trash")
    list:select(1)
  end
  vim.cmd.cd(vim.fn.fnameescape(root))
  vim.cmd.split(vim.fn.fnameescape(root .. "/moved/renamed.txt"))
  assert(harpoon.index() == 2, "Second mark did not publish its statusline index")
  vim.cmd.file(vim.fn.fnameescape(root .. "/moved/alternate-name.txt"))
  assert(harpoon.index() == nil, "A buffer name change kept a stale Harpoon index")
  vim.cmd.file(vim.fn.fnameescape(root .. "/moved/renamed.txt"))
  assert(harpoon.index() == 2, "Restoring the marked name did not restore the Harpoon index")
  local missing = root .. "/moved/external.txt"
  vim.fn.writefile({ "external fixture" }, missing)
  edit(missing)
  local missing_buf = vim.api.nvim_get_current_buf()
  list:add()
  assert(vim.uv.fs_unlink(missing))
  edit(root .. "/moved/renamed.txt")
  list:select(3)
  assert(vim.api.nvim_get_current_buf() ~= missing_buf and list:get(3).value == "moved/external.txt",
    "Harpoon opened an externally deleted unmodified buffer or removed its index")
  next_mark()
  assert(vim.api.nvim_get_current_buf() ~= missing_buf and harpoon.index() == 2,
    "Stepping forward did not skip the unavailable mark")
  local picker = harpoon.pick()
  assert(vim.wait(3000, function() return picker:count() == 2 and not picker:is_active() end),
    "Harpoon fuzzy picker did not exclude the unavailable mark")
  picker:close()
  vim.api.nvim_buf_set_lines(missing_buf, 0, -1, false, { "unsaved recovery" })
  list:select(3)
  assert(vim.api.nvim_get_current_buf() == missing_buf and vim.api.nvim_get_current_line() == "unsaved recovery",
    "Harpoon did not preserve access to unsaved changes in a missing file")
  edit(root .. "/moved/renamed.txt")
  picker = harpoon.pick()
  local recovery
  assert(vim.wait(3000, function()
    for index, item in ipairs(picker:items()) do
      if item.buf == missing_buf then recovery = index end
    end
    return recovery ~= nil and not picker:is_active()
  end), "Harpoon fuzzy picker did not offer the loaded recovery buffer")
  picker.list:move(recovery, true)
  picker:action("confirm")
  assert(vim.wait(3000, function() return vim.api.nvim_get_current_buf() == missing_buf end),
    "Picker did not open the original unsaved buffer")
  list:remove_at(3)
  edit(root .. "/moved/renamed.txt")
  vim.cmd.bdelete({ args = { tostring(missing_buf) }, bang = true })
  local transferable = root .. "/moved/transfer.txt"
  local destination = other .. "/transfer.txt"
  vim.fn.writefile({ "cross-project fixture" }, transferable)
  edit(transferable)
  list:add()
  vim.cmd.Oil()
  local source_buf = vim.api.nvim_get_current_buf()
  local transfer_row
  assert(vim.wait(3000, function()
    if not vim.bo[source_buf].modifiable then return false end
    for row, line in ipairs(vim.api.nvim_buf_get_lines(source_buf, 0, -1, false)) do
      if line:match("transfer%.txt%s*$") then
        transfer_row = row
        return true
      end
    end
  end), "Oil did not load the file to move")
  local transfer_line = vim.api.nvim_buf_get_lines(source_buf, transfer_row - 1, transfer_row, false)[1]
  vim.api.nvim_buf_set_lines(source_buf, transfer_row - 1, transfer_row, false, {})
  vim.cmd.Oil(vim.fn.fnameescape(other))
  assert(vim.wait(3000, function()
    return vim.bo.modifiable and oil.get_entry_on_line(0, 1) ~= nil
  end), "Oil did not load the destination directory")
  vim.api.nvim_buf_set_lines(0, -1, -1, false, { transfer_line })
  vim.cmd.write()
  assert(vim.wait(5000, function()
    local item = list:get(3)
    return not vim.uv.fs_stat(transferable) and vim.uv.fs_stat(destination) and item and item.value == destination
  end), "Oil's cross-project move did not preserve the original Harpoon slot")
  assert(harpoon.list() == second_list and second_list:length() == 1, "Cross-project move changed the destination working set")
  edit(root .. "/moved/renamed.txt")
  list:select(3)
  assert(vim.api.nvim_buf_get_name(0) == destination, "The original Harpoon slot did not follow the moved file")
  edit(root .. "/moved/renamed.txt")
  list:remove_at(3)
  require("persistence").save()
  local messages = vim.fn.execute("messages")
  assert(not messages:find("Error in command line", 1, true), messages)
end

local ok, err = xpcall(check, debug.traceback)
if not ok then
  io.stderr:write(err .. "\n")
  vim.cmd("cquit 1")
end
print(vim.env.NVIM_SMOKE_RESTART == "1"
  and "Harpoon order and project splits restored across restart"
  or "Picker, Oil file operations and views, Harpoon navigation, Git changes, Base46 refresh and project terminal passed")
vim.cmd("qa!")

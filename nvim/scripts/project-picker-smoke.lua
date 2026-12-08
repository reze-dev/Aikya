local function check()
  local base = assert(vim.env.NVIM_SMOKE_ROOT) .. "/project-catalog"
  local function write(path, lines)
    vim.fn.mkdir(vim.fs.dirname(path), "p")
    assert(vim.fn.writefile(lines or { "fixture" }, path) == 0)
  end
  local function edit(path)
    vim.cmd.edit(vim.fn.fnameescape(path))
  end

  local go = base .. "/open/go-project"
  local cargo = base .. "/visited/cargo-project"
  local python = base .. "/discover/python-project"
  local cmake = base .. "/discover/cpp-project"
  local tasks = base .. "/discover/task-project"
  local irrelevant = base .. "/visited/no-project"
  local removed = base .. "/visited/removed-file"
  write(go .. "/go.mod", { "module example.com/catalog", "go 1.22" })
  write(go .. "/notes/first.txt")
  write(go .. "/docs/second.txt")
  write(cargo .. "/Cargo.toml")
  write(cargo .. "/docs/old.txt")
  write(cargo .. "/docs/notes.txt")
  write(python .. "/pyproject.toml")
  write(cmake .. "/CMakeLists.txt")
  write(tasks .. "/.nvim-tasks.json", { "{}" })
  write(irrelevant .. "/other.txt")
  write(removed .. "/Cargo.toml")
  edit(go .. "/notes/first.txt")
  edit(go .. "/docs/second.txt")
  vim.v.oldfiles = { cargo .. "/docs/old.txt", go .. "/notes/first.txt", irrelevant .. "/other.txt", removed .. "/missing.txt" }
  local catalog = Snacks.picker.projects({ dev = { base .. "/discover" } })
  assert(vim.wait(5000, function() return not catalog:is_active() end), "Project discovery did not finish")

  local projects = {}
  local go_row
  for row, item in ipairs(catalog:items()) do
    local path = Snacks.picker.util.path(item)
    if path then
      projects[path] = (projects[path] or 0) + 1
      if path == go then go_row = row end
    end
  end
  assert(projects[go] == 1 and projects[cargo] == 1, "Projects from open buffers and recent files were not discovered once")
  assert(not projects[irrelevant] and not projects[removed], "Project discovery included a loose or unavailable file")
  if vim.fn.executable("fd") == 1 or vim.fn.executable("fdfind") == 1 then
    assert(projects[python] == 1 and projects[cmake] == 1 and projects[tasks] == 1,
      "Manifest-only projects were not discovered in the project search directory")
  end

  catalog.list:move(assert(go_row), true)
  catalog:action("confirm")
  assert(vim.wait(5000, function()
    local files = Snacks.picker.get({ source = "files" })[1]
    return files and not files:is_active() and files:cwd() == go
      and vim.iter(files:items()):any(function(item)
        return Snacks.picker.util.path(item) == go .. "/notes/first.txt"
      end)
  end), "Selecting the project did not open file discovery in its root")
  Snacks.picker.get({ source = "files" })[1]:close()
  vim.wait(1000, function() return #Snacks.picker.get() == 0 end)

  local persistence = require("persistence")
  vim.cmd.cd(vim.fn.fnameescape(cargo))
  edit(cargo .. "/docs/old.txt")
  vim.cmd.vsplit(vim.fn.fnameescape(cargo .. "/docs/notes.txt"))
  local harpoon = require("core.harpoon")
  harpoon.list():add()
  persistence.save()
  assert(vim.fn.filereadable(persistence.current()) == 1, "The fixture session was not saved")
  vim.cmd.only()
  vim.cmd.cd(vim.fn.fnameescape(go))
  edit(go .. "/docs/second.txt")
  local go_buffer = vim.api.nvim_get_current_buf()
  vim.api.nvim_buf_set_lines(go_buffer, 0, -1, false, { "unsaved Go notes" })
  vim.cmd.bcd(vim.fn.fnameescape(go .. "/docs"))
  vim.cmd.split(vim.fn.fnameescape(go .. "/notes/first.txt"))
  local other_edit = vim.api.nvim_get_current_buf()
  vim.api.nvim_buf_set_lines(other_edit, 0, -1, false, { "second unsaved edit" })
  vim.cmd.wincmd("p")

  local switch = assert(vim.fn.maparg("<leader>pp", "n", false, true).callback, "Project mapping is missing")
  switch()
  assert(vim.wait(3000, function()
    catalog = Snacks.picker.get({ source = "projects" })[1]
    return catalog
  end), "The project mapping did not open a picker")
  assert(vim.wait(5000, function() return not catalog:is_active() end))
  local cargo_row
  for row, item in ipairs(catalog:items()) do
    if Snacks.picker.util.path(item) == cargo then cargo_row = row end
  end
  catalog.list:move(assert(cargo_row, "The project mapping did not find the saved project"), true)
  catalog:action("confirm")
  assert(vim.wait(3000, function()
    local visible = {}
    for _, win in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
      visible[vim.api.nvim_buf_get_name(vim.api.nvim_win_get_buf(win))] = true
    end
    return visible[cargo .. "/docs/old.txt"] and visible[cargo .. "/docs/notes.txt"]
  end), "The project picker did not restore the saved session")
  assert(vim.fn.getcwd() == cargo and #Snacks.picker.get({ source = "files" }) == 0)
  assert(harpoon.list():get(1).value == "docs/notes.txt", "The restored project lost its Harpoon working set")
  assert(vim.bo[go_buffer].modified and vim.api.nvim_buf_get_lines(go_buffer, 0, -1, false)[1] == "unsaved Go notes",
    "Switching projects discarded the other project's unsaved text")
  assert(vim.bo[other_edit].modified and vim.api.nvim_buf_get_lines(other_edit, 0, -1, false)[1] == "second unsaved edit",
    "Restoring the layout changed a modified buffer in another window")
  assert(vim.fn.getcwd(-1, -1, go_buffer) == go .. "/docs", "Switching projects changed the old buffer's local directory")
  assert(vim.fn.readfile(go .. "/docs/second.txt")[1] == "fixture" and vim.fn.readfile(go .. "/notes/first.txt")[1] == "fixture",
    "Switching projects wrote another project's unsaved text to disk")
  print("Project discovery opened the selected root or restored its saved splits and Harpoon list")
end

local ok, err = xpcall(check, debug.traceback)
if not ok then
  io.stderr:write(err .. "\n")
  vim.cmd("cquit 1")
end
vim.cmd("qa!")

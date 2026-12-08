-- Comprehensive verification of overhauled IDE architecture, integrations, and edge cases.
local function check_startup_and_cache()
  assert(package.loaded.base46 == nil, "base46 should not be eagerly loaded on warm cached startup")
  assert(package.loaded.rustaceanvim == nil, "rustaceanvim should be lazy-loaded on rust filetype")
  assert(package.loaded["core.toolchain"] == nil, "core.toolchain should not load eagerly on warm startup")
  assert(not require("core.pack").is_loaded("mason.nvim"), "mason.nvim must remain lazy on warm startup")
  assert(vim.g.colors_name == "base46-rosepine", "Expected rosepine default theme, got " .. tostring(vim.g.colors_name))
  local b30, b16, bg = require("core.theme").palette()
  assert(type(b30) == "table" and b30.blue and type(b16) == "table" and bg == "dark", "Cached palette missing")
  assert(vim.api.nvim_get_hl(0, { name = "BufferLineIndicatorSelected", link = false }).fg ~= b30.black,
    "BufferLineIndicatorSelected must be visible")
  assert(vim.api.nvim_get_hl(0, { name = "WhichKeyBorder" }).link == "FloatBorder", "WhichKeyBorder link missing")
  assert(vim.api.nvim_get_hl(0, { name = "OilCreate" }).link == "DiffAdd", "OilCreate link missing")
  print("[PASS] Base46 cache, palette, highlight links, and lazy boundaries")
end

local function check_keymaps()
  local seen = {}
  local collisions = {}
  for _, mode in ipairs({ "n", "x", "o" }) do
    for _, km in ipairs(vim.api.nvim_get_keymap(mode)) do
      local lhs = km.lhs
      if lhs:find("^ ") then
        local key = mode .. ":" .. lhs
        if seen[key] then
          collisions[#collisions + 1] = key
        end
        seen[key] = true
      end
    end
  end
  assert(#collisions == 0, "Leader keymap collisions: " .. table.concat(collisions, ", "))
  -- Verify visual <leader>p (paste without yank) and normal <leader>pp (project switch) coexist cleanly.
  assert(vim.fn.maparg("<leader>p", "x") ~= "", "Missing visual <leader>p")
  assert(vim.fn.maparg("<leader>pp", "n") ~= "", "Missing normal <leader>pp")
  assert(vim.fn.maparg("<leader>uu", "n") ~= "", "Missing <leader>uu Undotree binding")
  assert(vim.fn.exists(":Undotree") == 2 and vim.fn.exists(":DiffTool") == 2 and vim.fn.exists(":Cfilter") == 2,
    "Missing Neovim 0.13 lazy built-in commands")
  print("[PASS] Keymap collision audit")
end

local function check_infrastructure_filetypes()
  local root = assert(vim.env.NVIM_SMOKE_ROOT, "Set NVIM_SMOKE_ROOT")
  local generic_manifest = root .. "/infra/ansible/resource.yaml"
  vim.fn.writefile({ "apiVersion: route.openshift.io/v1", "kind: Route", "spec: {}" }, generic_manifest)
  local drop_in = root .. "/infra/app.service.d/override.conf"
  vim.fn.mkdir(vim.fs.dirname(drop_in), "p")
  vim.fn.writefile({ "[Service]", "Restart=on-failure" }, drop_in)
  local cases = {
    { root .. "/infra/Containerfile", "dockerfile" },
    { root .. "/infra/docker-compose.yml", "yaml.docker-compose" },
    { root .. "/infra/compose.override.yaml", "yaml.docker-compose" },
    { root .. "/infra/composer.yaml", "yaml" },
    { root .. "/infra/docker-bake.hcl", "hcl" },
    { root .. "/infra/main.tf", "terraform" },
    { root .. "/infra/main.tfvars", "terraform-vars" },
    { root .. "/infra/app.service", "systemd" },
    { drop_in, "systemd" },
    { root .. "/infra/20-bridge.netdev", "systemd" },
    { root .. "/infra/25-bridge.network", "systemd" },
    { root .. "/infra/30-interface.link", "systemd" },
    { root .. "/infra/Jenkinsfile", "groovy" },
    { root .. "/infra/Jenkinsfile.release", "groovy" },
    { root .. "/infra/.env.prod", "env" },
    { root .. "/infra/plain.yaml", "yaml" },
    { root .. "/infra/helm/values.yaml", "yaml.helm-values" },
    { root .. "/infra/helm/templates/deploy.yaml", "helm" },
    { root .. "/infra/helm/templates/_helpers.tpl", "helm" },
    { root .. "/infra/helm/templates/NOTES.txt", "helm" },
    { root .. "/infra/helm/docs/templates/NOTES.txt", "text" },
    { root .. "/infra/ansible/site.yml", "yaml.ansible" },
    { generic_manifest, "yaml" },
    { root .. "/infra/ansible/.github/workflows/ci.yaml", "yaml" },
    { root .. "/infra/ansible/.gitlab-ci.yml", "yaml" },
    { root .. "/infra/ansible/k8s/deployment.yaml", "yaml" },
    { root .. "/infra/ansible/service.k8s.yml", "yaml" },
    { root .. "/infra/ansible/openshift/route.yaml", "yaml" },
    { root .. "/infra/ansible/route.openshift.yml", "yaml" },
  }
  for _, item in ipairs(cases) do
    vim.cmd.edit(vim.fn.fnameescape(item[1]))
    assert(vim.bo.filetype == item[2], ("Filetype mismatch for %s: expected %s, got %s"):format(item[1], item[2], vim.bo.filetype))
    if item[1] == drop_in then
      assert(vim.b.current_syntax == "systemd" and vim.fn.synID(1, 2, 1) > 0,
        "Systemd syntax did not highlight the drop-in section header")
    end
  end
  -- Verify yaml server filetypes remain strictly disjoint.
  require("core.pack").load({ "nvim-lspconfig" })
  local yamlls_fts = vim.lsp.config.yamlls.filetypes
  assert(#yamlls_fts == 1 and yamlls_fts[1] == "yaml", "yamlls must only attach to plain yaml")
  local terraform_fts = vim.lsp.config.terraformls.filetypes
  assert(vim.tbl_contains(terraform_fts, "terraform") and vim.tbl_contains(terraform_fts, "terraform-vars")
    and not vim.tbl_contains(terraform_fts, "hcl"), "Terraform LSP claimed generic HCL")
  local formatters = require("conform").formatters_by_ft
  local linters = require("lint").linters_by_ft
  assert(formatters.hcl == nil and linters.hcl == nil and formatters.terraform and linters.terraform,
    "Terraform formatter or linter claimed generic HCL")
  local css = root .. "/infra/theme.css"
  vim.fn.writefile({ "body { color: #9933ff; }" }, css)
  local css_events = 0
  local css_watcher = vim.api.nvim_create_autocmd("FileType", {
    pattern = "css",
    callback = function() css_events = css_events + 1 end,
  })
  vim.cmd.edit(vim.fn.fnameescape(css))
  vim.api.nvim_del_autocmd(css_watcher)
  assert(css_events == 1, "Loading Colorizer replayed an existing FileType hook")
  assert(vim.wait(3000, function()
    local colorizer = package.loaded.colorizer
    return colorizer and colorizer.is_buffer_attached(vim.api.nvim_get_current_buf())
  end), "Colorizer did not attach to the first CSS file")
  print("[PASS] The first CSS buffer initialized Colorizer with one FileType event")
  if vim.fn.executable("vscode-json-language-server") == 1 then
    local path = root .. "/infra/.nvim-tasks.json"
    vim.fn.writefile({ '{"lint":"not an argv array"}' }, path)
    vim.cmd.edit(vim.fn.fnameescape(path))
    local buf = vim.api.nvim_get_current_buf()
    assert(vim.wait(8000, function()
      return vim.iter(vim.diagnostic.get(buf)):any(function(item)
        return item.message:lower():find("array", 1, true) ~= nil
      end)
    end), "JSON server did not validate the task manifest against its built-in schema")
    print("[PASS] Live JSON schema validation for project tasks")
  end
  if vim.fn.executable("yaml-language-server") == 1 then
    local directory = root .. "/infra/ansible"
    vim.fn.mkdir(directory, "p")
    vim.fn.writefile({ vim.json.encode({
      type = "object",
      properties = { spec = { type = "object" } },
    }) }, directory .. "/route.schema.json")
    local manifest = directory .. "/schema-fixture.yaml"
    vim.fn.writefile({
      "# yaml-language-server: $schema=./route.schema.json",
      "apiVersion: route.openshift.io/v1",
      "kind: Route",
      "spec: invalid",
    }, manifest)
    vim.cmd.edit(vim.fn.fnameescape(manifest))
    local buf = vim.api.nvim_get_current_buf()
    assert(vim.wait(8000, function()
      local clients = vim.lsp.get_clients({ bufnr = buf })
      return #clients == 1 and clients[1].name == "yamlls" and vim.iter(vim.diagnostic.get(buf)):any(function(item)
        return item.lnum == 3 and item.message:lower():find("object", 1, true)
      end)
    end), "OpenShift Route did not receive its local schema diagnostic from yamlls")
    print("[PASS] OpenShift manifest uses its project-local YAML schema")
    vim.cmd.edit(vim.fn.fnameescape(root .. "/infra/plain.yaml"))
    assert(vim.wait(8000, function()
      local clients = vim.lsp.get_clients({ bufnr = 0 })
      return #clients == 1 and clients[1].name == "yamlls"
    end), "Plain YAML did not attach a dedicated YAML server")
  end
  if vim.fn.executable("ansible-language-server") == 1 then
    local workspace = root .. "/ansible-roles"
    local tasks = workspace .. "/roles/example/tasks/main.yml"
    vim.fn.mkdir(vim.fs.dirname(tasks), "p")
    vim.fn.writefile({ "---", "- name: Check host", "  ansible.builtin.ping:" }, tasks)
    local playbook = workspace .. "/site.yml"
    vim.fn.writefile({ "---", "- hosts: all", "  roles:", "    - example" }, playbook)
    vim.cmd.edit(vim.fn.fnameescape(playbook))
    local playbook_buf = vim.api.nvim_get_current_buf()
    vim.cmd.edit(vim.fn.fnameescape(tasks))
    assert(vim.wait(8000, function()
      local attached = vim.lsp.get_clients({ bufnr = 0 })
      local parent = vim.lsp.get_clients({ bufnr = playbook_buf, name = "ansiblels" })[1]
      return #attached == 1 and parent and attached[1].id == parent.id and parent.root_dir == workspace
    end), "Ansible playbook and role task did not share the root of the roles directory")
    print("[PASS] Ansible role tasks and playbooks share one dedicated LSP workspace")
  end
  if vim.fn.executable("helm_ls") == 1 then
    local chart = root .. "/helm-live"
    local values = chart .. "/values.yaml"
    local template = chart .. "/templates/deploy.yaml"
    vim.fn.mkdir(vim.fs.dirname(template), "p")
    vim.fn.writefile({ "apiVersion: v2", "name: fixture", "version: 0.1.0" }, chart .. "/Chart.yaml")
    vim.fn.writefile({ "replicaCount: 3" }, values)
    vim.fn.writefile({ "apiVersion: apps/v1", "kind: Deployment", "spec:", "  replicas: {{ .Values.replicaCount }}" }, template)
    vim.cmd.edit(vim.fn.fnameescape(values))
    local values_buf = vim.api.nvim_get_current_buf()
    vim.cmd.edit(vim.fn.fnameescape(template))
    local template_buf = vim.api.nvim_get_current_buf()
    assert(vim.wait(10000, function()
      local source = vim.lsp.get_clients({ bufnr = template_buf })
      local target = vim.lsp.get_clients({ bufnr = values_buf })
      return #source == 1 and #target == 1 and source[1].id == target[1].id
        and source[1].name == "helm_ls" and source[1].root_dir == chart
    end), "Helm template and values did not share a single dedicated server")
    local client = vim.lsp.get_clients({ bufnr = template_buf, name = "helm_ls" })[1]
    assert(vim.wait(6000, function()
      local response = client:request_sync("textDocument/definition", {
        textDocument = vim.lsp.util.make_text_document_params(template_buf),
        position = { line = 3, character = 27 },
      }, 1000, template_buf)
      local result = response and response.result
      local location = result and (result.uri and result or result[1])
      return location and (location.uri or location.targetUri) == vim.uri.from_buf(values_buf)
    end, 200), "Helm definition did not resolve from the template to the chart values")
    print("[PASS] Helm templates navigate to chart values through a dedicated LSP")
  end
  if vim.fn.executable("docker-compose-langserver") == 1 then
    local stack = root .. "/standalone compose"
    vim.fn.mkdir(stack, "p")
    vim.fn.writefile({ "services:", "  app:", "    image: alpine" }, stack .. "/compose.override.yaml")
    vim.cmd.edit(vim.fn.fnameescape(stack .. "/compose.override.yaml"))
    assert(vim.wait(8000, function()
      local clients = vim.lsp.get_clients({ bufnr = 0 })
      return #clients == 1 and clients[1].name == "docker_compose_language_service" and clients[1].root_dir == stack
    end), "Standalone Compose variant did not attach a dedicated server at its directory")
    local compose_buf = vim.api.nvim_get_current_buf()
    local compose = vim.lsp.get_clients({ bufnr = compose_buf, name = "docker_compose_language_service" })[1]
    vim.api.nvim_buf_set_lines(compose_buf, 2, 3, false, { "    ima" })
    local reply = compose:request_sync("textDocument/completion", {
      textDocument = { uri = vim.uri.from_buf(compose_buf) },
      position = { line = 2, character = 7 },
    }, 5000, compose_buf)
    local result = reply and reply.result
    assert(type(result) == "table" and vim.iter(result.items or result):any(function(item)
      return item.label == "image" or item.label == "image:"
    end), "Compose schema did not suggest the image property: " .. vim.inspect(reply):sub(1, 1200))
    vim.bo[compose_buf].modified = false
    local compose_dir = root .. "/infra"
    vim.fn.mkdir(compose_dir .. "/nested", "p")
    vim.fn.writefile({ "services: {}" }, compose_dir .. "/docker-compose.yml")
    vim.fn.writefile({ "services: {}" }, compose_dir .. "/nested/compose.override.yaml")
    vim.cmd.edit(vim.fn.fnameescape(compose_dir .. "/docker-compose.yml"))
    local base_buf = vim.api.nvim_get_current_buf()
    vim.cmd.edit(vim.fn.fnameescape(compose_dir .. "/nested/compose.override.yaml"))
    assert(vim.wait(8000, function()
      local clients = vim.lsp.get_clients({ bufnr = 0 })
      local base = vim.lsp.get_clients({ bufnr = base_buf, name = "docker_compose_language_service" })[1]
      return #clients == 1 and base and clients[1].id == base.id and base.root_dir == compose_dir
    end), "Compose override did not share the base file's workspace")
    print("[PASS] Compose variants use the dedicated server and offer schema completion")
  end
  print("[PASS] Infrastructure filetype routing and disjoint LSP config")
end

local function check_harpoon_oil_lualine()
  local root = vim.env.NVIM_SMOKE_ROOT .. "/navproj"
  vim.cmd.edit(vim.fn.fnameescape(root .. "/alpha.txt"))
  require("core.pack").load({ "harpoon", "lualine.nvim" })
  local harpoon = require("core.harpoon")
  local list = harpoon.list()
  list:add()
  assert(vim.wait(1000, function() return vim.b.ide_harpoon_index == 1 end), "Harpoon buffer index missing")
  require("lualine").refresh({ force = true, place = { "statusline" } })
  local stl = vim.api.nvim_eval_statusline(vim.o.statusline, { maxwidth = 180 }).str
  assert(stl:find("H:1", 1, true) ~= nil, "Evil-lualine did not show Harpoon index: " .. stl)

  -- Check Oil context statusline
  vim.cmd.Oil()
  assert(vim.wait(2000, function() return vim.bo.filetype == "oil" end), "Oil did not open")
  require("lualine").refresh({ force = true, place = { "statusline" } })
  local oil_stl = vim.api.nvim_eval_statusline(vim.o.statusline, { maxwidth = 180 }).str
  assert(oil_stl:find("OIL ", 1, true) ~= nil and not oil_stl:find("oil://", 1, true),
    "Oil statusline should show clean OIL context: " .. oil_stl)

  -- Check light Base46 theme switch updates palette & lualine
  vim.cmd.colorscheme("base46-ayu_light")
  assert(vim.o.background == "light", "Light Base46 theme did not switch background")
  local light_b30 = require("core.theme").palette()
  assert(light_b30.black == "#fafafa", "Active theme palette did not update")
  vim.cmd.colorscheme("base46-rosepine")
  assert(vim.o.background == "dark", "Dark Base46 theme did not restore background")
  print("[PASS] Harpoon statusline index, Oil context statusline, and light/dark Base46 switch")
end

local function check_adaptive_statusline()
  local root = vim.env.NVIM_SMOKE_ROOT .. "/navproj"
  local file = root .. "/" .. string.rep("界-layout%", 10) .. "-fixture.txt"
  vim.fn.writefile({ "fixture" }, file)
  local original_width = vim.o.columns
  vim.o.columns = 152
  vim.cmd.vsplit(vim.fn.fnameescape(file))
  assert(vim.fn.winwidth(0) <= 80, "The fixture did not make a narrow split")

  local buf = vim.api.nvim_get_current_buf()
  vim.b.gitsigns_status_dict = { root = root, added = 1, changed = 0, removed = 0 }
  vim.api.nvim_exec_autocmds("User", { pattern = "GitSignsUpdate", data = { buffer = buf } })
  vim.b.ide_harpoon_index = 2
  vim.b.ide_build_status = "BUILD FAILED"
  vim.b.ide_test_status = "TEST OK"
  vim.diagnostic.set(vim.api.nvim_create_namespace("adaptive-statusline"), buf, {
    { lnum = 0, col = 0, message = "fixture diagnostic", severity = vim.diagnostic.severity.ERROR },
  })
  local function render()
    require("lualine").refresh({ force = true, place = { "statusline" } })
    return vim.api.nvim_eval_statusline(vim.o.statusline, { maxwidth = vim.o.columns }).str
  end
  local wide = render()
  assert(wide:find("navproj", 1, true) and wide:find("layout%", 1, true),
    "A narrow split collapsed the full-width layout: " .. wide)

  vim.o.columns = 64
  local narrow = render()
  for _, label in ipairs({ "NORMAL", ".txt", "H:2", "BUILD FAILED", "TEST OK" }) do
    assert(narrow:find(label, 1, true), "Narrow status lost " .. label .. ": " .. narrow)
  end

  vim.cmd.Oil()
  assert(vim.wait(2000, function() return vim.bo.filetype == "oil" end))
  local oil = render()
  local _, oil_labels = oil:gsub("OIL", "")
  assert(oil_labels == 1 and oil:find("NORMAL", 1, true), "Narrow Oil context was duplicated or clipped: " .. oil)
  vim.cmd.close()
  vim.o.columns = original_width
  print("[PASS] Global statusline adapts to a narrow terminal and retains state across splits")
end

local function check_gdb_dap_and_run()
  local cdir = vim.env.NVIM_SMOKE_ROOT .. "/c_gdb"
  vim.cmd.edit(vim.fn.fnameescape(cdir .. "/main.c"))
  local project = require("core.project")
  local exes = project.find_executables(cdir)
  assert(#exes == 1 and vim.endswith(exes[1], "/prog"), "Expected single executable discovery: " .. vim.inspect(exes))

  -- Test :Run automatic executable discovery in C
  vim.cmd.Run()
  local run_buf = vim.api.nvim_get_current_buf()
  assert(vim.bo[run_buf].buftype == "terminal", ":Run did not launch terminal")
  assert(vim.wait(5000, function()
    return table.concat(vim.api.nvim_buf_get_lines(run_buf, 0, -1, false), "\n"):find("42", 1, true) ~= nil
  end), "C :Run did not output 42")
  for _, term in ipairs(Snacks.terminal.list()) do
    if term.buf == run_buf then term:close() end
  end

  -- Test native GDB DAP session
  vim.cmd.edit(vim.fn.fnameescape(cdir .. "/main.c"))
  require("core.pack").load({ "nvim-dap", "lualine.nvim" })
  local dap = require("dap")
  vim.api.nvim_win_set_cursor(0, { 4, 0 })
  dap.toggle_breakpoint()
  dap.run({
    type = "gdb",
    name = "gdb smoke",
    request = "launch",
    program = exes[1],
    cwd = cdir,
  })
  assert(vim.wait(10000, function()
    local s = dap.session()
    return s and s.current_frame and s.current_frame.line == 4
  end), "GDB DAP did not hit breakpoint")
  local session = dap.session()
  local val, eval_err
  session:evaluate({ expression = "value", frameId = session.current_frame.id, context = "watch" }, function(e, r)
    val, eval_err = r and r.result, e
  end)
  assert(vim.wait(3000, function() return val or eval_err end), "GDB evaluate timed out")
  assert(not eval_err and tostring(val):find("41", 1, true), "Expected 41, got " .. vim.inspect({ val, eval_err }))
  dap.step_over()
  assert(vim.wait(5000, function() return session.current_frame and session.current_frame.line > 4 end), "GDB step over failed")
  dap.terminate()
  assert(vim.wait(5000, function() return not dap.session() and not vim.g.ide_debug_active end), "GDB terminate failed")
  print("[PASS] C auto-run discovery and native GDB DAP debugging")
end

local function check_python_module_run_and_tasks()
  local pydir = vim.env.NVIM_SMOKE_ROOT .. "/pymod"
  vim.cmd.edit(vim.fn.fnameescape(pydir .. "/mypkg/__init__.py"))
  local tasks = require("core.build").complete_tasks("")
  assert(vim.tbl_contains(tasks, "hello"), "Task completion missing 'hello': " .. vim.inspect(tasks))
  vim.cmd("Task hello")
  assert(vim.wait(5000, function() return vim.b.ide_build_status == "BUILD OK" end), "Task hello did not complete")
  vim.cmd("Run -m mypkg")
  local buf = vim.api.nvim_get_current_buf()
  assert(vim.wait(5000, function()
    return table.concat(vim.api.nvim_buf_get_lines(buf, 0, -1, false), "\n"):find("PKG_OK", 1, true) ~= nil
  end), "Python :Run -m did not run module")
  for _, term in ipairs(Snacks.terminal.list()) do
    if term.buf == buf then term:close() end
  end
  print("[PASS] Python :Run -m module execution and .nvim-tasks.json completion")
end

local function check_task_project_switch()
  local base = vim.env.NVIM_SMOKE_ROOT
  local first, second = base .. "/tasks-first", base .. "/tasks-second"
  vim.fn.mkdir(first .. "/nested", "p")
  vim.fn.mkdir(second, "p")
  vim.fn.writefile({ '{"same":["pwd"],"broken":["echo",{}]}' }, first .. "/.nvim-tasks.json")
  vim.fn.writefile({ '{"same":["echo","WRONG_PROJECT"]}' }, second .. "/.nvim-tasks.json")
  vim.cmd.edit(vim.fn.fnameescape(first .. "/nested/fixture.txt"))
  local origin = vim.api.nvim_get_current_buf()
  assert(require("core.project").root() == first, "Task manifest did not establish a project root")
  local select, confirm = vim.ui.select
  vim.ui.select = function(items, opts, callback)
    assert(vim.tbl_contains(items, "same"))
    assert(opts.format_item("broken") == "broken", "Malformed task broke picker rendering")
    confirm = callback
  end
  local ok, err = pcall(vim.cmd.Tasks)
  vim.ui.select = select
  assert(ok, err)
  assert(confirm, "Task picker did not open")
  vim.cmd.tabnew(vim.fn.fnameescape(second .. "/fixture.txt"))
  confirm("same")
  assert(vim.wait(5000, function() return vim.b[origin].ide_build_status == "BUILD OK" end),
    "Task did not report completion in its originating project")
  assert(vim.b.ide_build_status == nil, "Task status leaked into another project")
  local output = vim.fn.getqflist()
  assert(vim.iter(output):any(function(item) return item.text == first end),
    "Task did not run from the selected project's root: " .. vim.inspect(output))
  vim.cmd.tabclose()
  print("[PASS] Task picker retains its project and working directory after a tab switch")
end

local function check_nested_build_status()
  local outer = vim.env.NVIM_SMOKE_ROOT .. "/nested-build"
  local inner = outer .. "/inner"
  vim.fn.mkdir(inner, "p")
  local wait_for_release = 'for i in 1 2 3 4 5 6 7 8 9 10; do [ -f release ] && exit 0; sleep 0.3; done; exit 1'
  vim.fn.writefile({ vim.json.encode({ build = { "sh", "-c", wait_for_release } }) }, outer .. "/.nvim-tasks.json")
  vim.fn.writefile({ '{"build":["false"]}' }, inner .. "/.nvim-tasks.json")
  vim.cmd.edit(vim.fn.fnameescape(outer .. "/outer.txt"))
  local outer_buf = vim.api.nvim_get_current_buf()
  local outer_tab = vim.api.nvim_get_current_tabpage()
  vim.cmd("Task build")
  vim.cmd.tabnew(vim.fn.fnameescape(inner .. "/inner.txt"))
  local inner_buf = vim.api.nvim_get_current_buf()
  local status = require("core.build").status
  assert(status(outer_buf) == "BUILD" and status(inner_buf) == nil, "Outer build appeared in its nested project")
  vim.cmd("Task build")
  vim.api.nvim_set_current_tabpage(outer_tab)
  assert(vim.wait(2000, function() return status(inner_buf) == "BUILD FAILED" end), "Inner build did not finish")
  vim.fn.writefile({}, outer .. "/release")
  assert(vim.wait(2000, function() return status(outer_buf) == "BUILD OK" end), "Outer build did not finish")
  assert(status(inner_buf) == "BUILD FAILED", "Outer completion overwrote the nested build result")
  vim.cmd.edit(vim.fn.fnameescape(inner .. "/opened-after-build.txt"))
  assert(status() == "BUILD FAILED", "A newly opened nested buffer did not inherit its own project status")
  require("lualine").refresh({ place = { "statusline" }, force = true })
  local shown = vim.api.nvim_eval_statusline(vim.o.statusline, { maxwidth = 160 }).str
  assert(shown:find("BUILD FAILED", 1, true), "Nested build result was missing from the statusline")
  print("[PASS] Concurrent nested builds keep independent status in existing and newly opened buffers")
end

local function check_build_stop()
  local root = vim.env.NVIM_SMOKE_ROOT .. "/stop-build"
  vim.fn.mkdir(root, "p")
  local command = "sleep 8 & echo ready > started; wait; echo escaped > escaped"
  vim.fn.writefile({ vim.json.encode({ slow = { "sh", "-c", command }, done = { "true" } }) }, root .. "/.nvim-tasks.json")
  vim.cmd.edit(vim.fn.fnameescape(root .. "/build.txt"))
  vim.cmd("Task slow")
  assert(vim.wait(2000, function() return vim.uv.fs_stat(root .. "/started") end), "Build child did not start")
  vim.cmd.BuildStop()
  local status = require("core.build").status
  assert(vim.wait(2000, function() return status() == "BUILD CANCELED" end), "Build child kept the job open after cancellation")
  assert(vim.fn.getqflist({ title = 1 }).title:find("(canceled)", 1, true))
  require("lualine").refresh({ place = { "statusline" }, force = true })
  assert(vim.api.nvim_eval_statusline(vim.o.statusline, { maxwidth = 160 }).str:find("BUILD CANCELED", 1, true))
  assert(not vim.uv.fs_stat(root .. "/escaped"))
  vim.cmd("Task done")
  assert(vim.wait(2000, function() return status() == "BUILD OK" end), "Canceled build prevented the next task")
  print("[PASS] BuildStop cancels a task and its child and allows a new build")
end

local function check_missing_tools_graceful()
  local orig_path = vim.env.PATH
  local json_server = vim.fn.exepath("vscode-json-language-server")
  vim.env.PATH = "/nonexistent"
  local ok_build = pcall(vim.cmd, "Build")
  assert(ok_build, ":Build errored when tool missing")
  local ok_lint = pcall(vim.cmd, "Lint")
  assert(ok_lint, ":Lint errored when tool missing")
  local path = vim.env.NVIM_SMOKE_ROOT .. "/json-without-server.json"
  vim.cmd.edit(vim.fn.fnameescape(path))
  local ready = false
  vim.lsp.config.jsonls.root_dir(vim.api.nvim_get_current_buf(), function() ready = true end)
  assert(not ready, "JSON LSP attempted to start without its executable")
  vim.env.PATH = orig_path
  if json_server ~= "" then
    local root = vim.env.NVIM_SMOKE_ROOT .. "/local-json"
    vim.fn.mkdir(root .. "/node_modules/.bin", "p")
    vim.fn.mkdir(root .. "/config", "p")
    vim.fn.writefile({ '{"name":"local-json-fixture"}' }, root .. "/package.json")
    assert(vim.uv.fs_symlink(json_server, root .. "/node_modules/.bin/vscode-json-language-server"))
    vim.env.PATH = table.concat(vim.tbl_filter(function(dir)
      return vim.fn.executable(vim.fs.joinpath(dir, "vscode-json-language-server")) == 0
    end, vim.split(orig_path, ":", { plain = true, trimempty = true })), ":")
    assert(vim.fn.executable("vscode-json-language-server") == 0)
    vim.cmd.edit(vim.fn.fnameescape(root .. "/config/local.json"))
    assert(vim.wait(5000, function()
      local client = vim.lsp.get_clients({ bufnr = 0, name = "jsonls" })[1]
      return client and client.root_dir == root
    end), "Local JSON server did not attach in a non-Git project without a global executable")
    vim.env.PATH = orig_path
  end
  print("[PASS] Missing-tool graceful degradation")
end

local function run()
  local mode = vim.env.NVIM_OVERHAUL_MODE or "all"
  if mode == "startup" then
    check_startup_and_cache()
    check_keymaps()
  elseif mode == "all" then
    check_infrastructure_filetypes()
    check_harpoon_oil_lualine()
    check_adaptive_statusline()
    check_gdb_dap_and_run()
    check_python_module_run_and_tasks()
    check_task_project_switch()
    check_nested_build_status()
    check_build_stop()
    check_missing_tools_graceful()
  end
end

local ok, err = xpcall(run, debug.traceback)
if not ok then
  io.stderr:write(tostring(err) .. "\n")
  vim.cmd("cquit 1")
end
vim.cmd("qa!")

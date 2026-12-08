local function check()
  local mode = vim.env.NVIM_SMOKE_ACTION
  if mode == "build" or mode == "cargo-options" or mode == "build-targets" then
    local commands = mode == "cargo-options"
      and { "Build check --features smoke-feature", "Build --features smoke-feature" }
      or { "Build" }
    if mode == "build-targets" then
      commands = { "Build validate debug" }
    end
    for _, command in ipairs(commands) do
      vim.cmd(command)
      assert(vim.wait(20000, function() return vim.b.ide_build_status ~= "BUILD" end, 25), "Build timed out")
      assert(vim.b.ide_build_status == "BUILD OK", vim.inspect(vim.fn.getqflist({ title = 1, items = 1 })))
    end
    if mode == "build-targets" then
      for _, target in ipairs({ "debug", "validate" }) do
        assert(vim.fn.filereadable(target) == 1, "Build did not produce " .. target)
      end
    end
    print("Build passed for " .. vim.bo.filetype)
  elseif mode == "task-failure" then
    local buf = vim.api.nvim_get_current_buf()
    local function run_task(name, status)
      vim.cmd.Task(name)
      assert(vim.wait(5000, function() return vim.b[buf].ide_build_status == status end),
        "Unexpected task status for " .. name .. ": " .. tostring(vim.b[buf].ide_build_status))
    end
    local function check_failure(message)
      local list = vim.fn.getqflist({ title = 1, items = 1 })
      assert(list.title:match("%(failed%)$") and vim.iter(list.items):any(function(item)
        return item.text:find(message, 1, true)
      end), vim.inspect(list))
      vim.cmd.cclose()
    end
    run_task("ok", "BUILD OK")
    run_task("missing", "BUILD FAILED")
    check_failure("Build tool missing from PATH: nvim-smoke-nonexistent-tool")
    run_task("signal", "BUILD FAILED")
    check_failure("Build process terminated by signal")
    if vim.fn.has("unix") == 1 then
      vim.cmd.Task("stubborn")
      assert(vim.wait(2000, function() return vim.fn.filereadable("task-ready") == 1 end),
        "The shell did not start its child")
      vim.cmd.BuildStop()
      assert(vim.wait(2500, function() return vim.b[buf].ide_build_status == "BUILD CANCELED" end),
        "BuildStop left a task running after it ignored SIGTERM")
      assert(vim.fn.getqflist({ title = 1 }).title:match("%(canceled%)$"))
    end
    run_task("ok", "BUILD OK")
    print("Project tasks reported failures, supported cancellation, and could be retried")
  elseif mode == "go-generators" then
    if vim.fn.executable("gomodifytags") == 0 then return end
    local file = vim.api.nvim_buf_get_name(0)
    local original = vim.fn.readfile(file)
    vim.api.nvim_buf_set_lines(0, 3, 4, false, { "\tFullName string" })
    vim.api.nvim_win_set_cursor(0, { 4, 1 })
    local function map(key)
      assert(vim.fn.maparg(vim.g.mapleader .. key, "n", false, true).callback)()
    end
    map("Ga")
    assert(vim.wait(5000, function()
      return vim.api.nvim_get_current_line():find('`json:"full_name,omitempty"`', 1, true)
    end), "Go tag generator did not use unsaved struct fields")
    map("Gr")
    assert(vim.wait(5000, function()
      return vim.trim(vim.api.nvim_get_current_line()) == "FullName string"
    end), "Go tag generator did not remove the generated JSON tag")
    assert(vim.bo.modified and vim.deep_equal(vim.fn.readfile(file), original), "Tag mappings wrote to disk")
    print("Go struct tag mappings edited unsaved text and left the file on disk intact")
  elseif mode == "go-impl" then
    if vim.fn.executable("impl") == 0 then return end
    local buf = vim.api.nvim_get_current_buf()
    local file = vim.api.nvim_buf_get_name(0)
    local original = vim.fn.readfile(file)
    assert(vim.treesitter.get_parser(0, "go")):parse()
    vim.api.nvim_win_set_cursor(0, { 4, 2 })
    local input = vim.ui.input
    vim.ui.input = function(_, submit) submit("io.Reader") end
    assert(vim.fn.maparg(vim.g.mapleader .. "Gi", "n", false, true).callback)()
    vim.ui.input = input
    vim.cmd.enew()
    assert(vim.wait(8000, function()
      local lines = vim.api.nvim_buf_get_lines(buf, 5, -1, false)
      return table.concat(lines, "\n"):find("func (recv *Record) Read(", 1, true)
    end), "Go interface generator did not insert a method for Record after its declaration")
    assert(vim.bo[buf].modified and vim.deep_equal(vim.fn.readfile(file), original), "Go interface generator wrote to disk")
    assert(vim.api.nvim_get_current_line() == "", "Go interface generator edited the newly focused buffer")
    print("Go interface mapping generated an io.Reader method in the buffer")
  elseif mode == "go-iferr" then
    if vim.fn.executable("iferr") == 0 then return end
    local file = vim.api.nvim_buf_get_name(0)
    local original = vim.fn.readfile(file)
    vim.api.nvim_win_set_cursor(0, { 6, #original[6] - 1 })
    assert(vim.fn.maparg(vim.g.mapleader .. "Ge", "n", false, true).callback)()
    local lines = vim.api.nvim_buf_get_lines(0, 6, 9, false)
    assert(vim.deep_equal(vim.tbl_map(vim.trim, lines), { "if err != nil {", "return err", "}" }),
      "Go error generator did not insert a returning guard: " .. vim.inspect(lines))
    assert(vim.bo.modified and vim.deep_equal(vim.fn.readfile(file), original), "Go error generator wrote to disk")
    print("Go if err mapping inserted a matching return guard in the buffer")
  elseif mode == "go-tags" then
    local root = vim.fn.getcwd()
    local go = require("languages.go")
    vim.cmd("GoBuildTags feature")
    local client
    assert(vim.wait(5000, function()
      client = vim.lsp.get_clients({ bufnr = 0, name = "gopls" })[1]
      return client ~= nil
    end), "gopls did not attach with build tags")
    assert(vim.tbl_contains(client.settings.gopls.buildFlags or {}, "-tags=feature"))
    assert(vim.tbl_contains(go.command(root .. "/peer", "build", { "./..." }), "-tags=feature"),
      "A workspace peer did not inherit the build tag")
    assert(not vim.tbl_contains(go.command(root .. "/../go", "build", { "./..." }), "-tags=feature"),
      "Another project inherited the build tag")
    vim.cmd.edit("go.work")
    vim.cmd.Build()
    assert(vim.wait(10000, function() return vim.b.ide_build_status ~= "BUILD" end))
    assert(vim.b.ide_build_status == "BUILD OK", vim.inspect(vim.fn.getqflist({ title = 1, items = 1 })))
    vim.cmd.edit("main_test.go")
    require("neotest").run.run(vim.api.nvim_buf_get_name(0))
    assert(vim.wait(10000, function()
      local status = vim.b.ide_test_status
      return status and status ~= "TEST"
    end), "Tagged Go test did not finish")
    assert(vim.b.ide_test_status == "TEST OK", "Neotest did not compile the tagged test dependency")
    local cwd = vim.fn.getcwd()
    vim.cmd.cd(vim.fn.fnameescape(vim.fs.dirname(cwd)))
    vim.cmd("Build coverage")
    assert(vim.wait(10000, function() return vim.b.ide_build_status ~= "BUILD" end))
    assert(vim.b.ide_build_status == "BUILD OK", "Coverage did not run with the workspace's build tag")
    assert(vim.iter(vim.fn.getqflist()):any(function(item)
      return item.text:match("coverage:%s+[%d.]+%% of statements")
    end), "Go coverage percentage did not reach quickfix")
    vim.cmd.cd(vim.fn.fnameescape(cwd))
    vim.cmd.edit("main.go")
    vim.cmd.Run()
    local terminal = vim.api.nvim_get_current_buf()
    assert(vim.bo[terminal].buftype == "terminal" and vim.b[terminal].snacks_terminal.cwd == root)
    assert(vim.wait(10000, function()
      return vim.iter(vim.api.nvim_buf_get_lines(terminal, 0, -1, false)):any(function(line)
        return line == "FEATURE_RUN"
      end)
    end), "Run did not execute the Go package with its active build tag")
    vim.cmd.buffer(vim.fn.bufnr(cwd .. "/main.go"))
    vim.cmd("GoBuildTags clear")
    assert(not vim.tbl_contains(client.settings.gopls.buildFlags or {}, "-tags=feature"))
    assert(not vim.tbl_contains(go.command(root, "build", { "./..." }), "-tags=clear"))
    print("Go workspace tags reached gopls, build, test, coverage and run without leaking to another project")
  elseif mode == "test-scopes" then
    local passing = vim.b[vim.api.nvim_get_current_buf()]
    local sibling = vim.fn.bufadd(vim.fn.getcwd() .. "/sibling/sibling_test.go")
    vim.fn.bufload(sibling)
    local function run_mapping(key)
      local mapping = vim.fn.maparg(vim.g.mapleader .. key, "n", false, true)
      assert(type(mapping.callback) == "function", "Missing test mapping " .. key)
      mapping.callback()
    end
    run_mapping("tp")
    assert(vim.wait(15000, function()
      return vim.b.ide_test_status == "TEST OK"
    end), "Selected package test did not pass")
    assert(not vim.b[sibling].ide_test_status, "Package run included a sibling package")
    local release = vim.fn.getcwd() .. "/release-build"
    vim.fn.writefile({ vim.json.encode({
      concurrent = { "sh", "-c", [[
        i=0
        while [ ! -f release-build ]; do
          i=$((i + 1))
          [ "$i" -lt 600 ] || exit 2
          sleep 0.05
        done
        printf '%s\n' 'package/package_test.go:3:1: build fixture'
        exit 1
      ]] },
    }) }, ".nvim-tasks.json")
    vim.cmd("Task concurrent")
    local build_list = vim.fn.getqflist({ id = 0 }).id
    run_mapping("ta")
    assert(vim.wait(15000, function()
      return vim.b[sibling].ide_test_status == "TEST FAILED"
    end), "Project run did not include the failing sibling package")
    assert(passing.ide_test_status == "TEST OK" and passing.ide_test_counts.passed == 2 and passing.ide_test_counts.failed == 0,
      "Unexpected passing-file status: " .. vim.inspect({ passing.ide_test_status, passing.ide_test_counts }))
    local sibling_counts = vim.b[sibling].ide_test_counts
    assert(sibling_counts.passed == 1 and sibling_counts.failed == 1,
      "The failing file did not count the successful subtest and the independent parent failure")
    assert(vim.wait(5000, function()
      return vim.iter(vim.fn.getqflist()):any(function(item)
        return item.bufnr == sibling and item.lnum == 5 and item.type == "E"
          and item.text:find("sibling test ran", 1, true)
      end)
    end), "Go test failure did not reach quickfix with its source location and message")
    vim.cmd.cfirst()
    assert(vim.api.nvim_get_current_buf() == sibling and vim.fn.line(".") == 5,
      "Quickfix did not jump to the failing Go test")
    require("core.pack").load("lualine.nvim")
    assert(vim.wait(3000, function()
      local rendered = vim.api.nvim_eval_statusline(vim.o.statusline, { maxwidth = 160 }).str
      return rendered:find("TEST FAILED", 1, true)
    end), "The statusline did not show the failure after the quickfix jump")
    local test_list = vim.fn.getqflist({ id = 0 }).id
    assert(test_list ~= build_list, "Neotest overwrote the in-flight task list")
    vim.fn.writefile({}, release)
    assert(vim.wait(5000, function()
      return vim.iter(vim.fn.getqflist({ id = build_list, items = 1 }).items):any(function(item)
        return item.valid == 1 and item.lnum == 3 and item.text:find("build fixture", 1, true)
      end)
    end), "The task did not publish its diagnostic to its original list")
    assert(vim.fn.getqflist({ id = 0 }).id == test_list, "Task completion replaced the selected test results")
    vim.cmd.colder()
    assert(vim.fn.getqflist({ id = 0 }).id == build_list, "Quickfix history did not retain the task list")
    vim.cmd.cnewer()
    assert(vim.fn.getqflist({ id = 0 }).id == test_list, "Quickfix history did not retain the test list")
    print("Go test scopes, statusline, quickfix jump, and independent task results passed")
  elseif mode == "test-overlap" then
    local root = vim.uv.cwd()
    local slow = vim.api.nvim_get_current_buf()
    local fast_path = root .. "/sibling/sibling_test.go"
    local fast = vim.fn.bufadd(fast_path)
    vim.fn.bufload(fast)
    local test = require("neotest")
    local adapter = require("neotest-golang")
    local build_spec = adapter.build_spec
    local release_stream = require("nio").control.event()
    adapter.build_spec = function(args)
      local spec = build_spec(args)
      if spec and spec.stream and args.tree:data().path == fast_path then
        local stream = spec.stream
        spec.stream = function(read)
          return stream(function()
            release_stream.wait()
            return read()
          end)
        end
      end
      return spec
    end
    test.run.run(vim.api.nvim_buf_get_name(slow))
    assert(vim.wait(12000, function()
      if vim.b[slow].ide_test_status ~= "TEST" or not vim.uv.fs_stat(root .. "/slow/started") then return false end
      for _, id in ipairs(test.state.adapter_ids()) do
        local counts = test.state.status_counts(id, { buffer = slow })
        if counts and counts.passed > 0 then return true end
      end
    end), "The slow run did not stream its early passing test while still running")
    test.run.run(fast_path)
    assert(vim.wait(10000, function() return vim.b[fast].ide_test_status == "TEST FAILED" end),
      "The fast run did not finish while the slow run was active")
    local counts = vim.b[fast].ide_test_counts
    assert(vim.deep_equal(counts, { passed = 1, failed = 1, skipped = 0 }),
      "Completed Go output was lost while live streaming was delayed: " .. vim.inspect(counts))
    assert(vim.wait(5000, function()
      return vim.iter(vim.fn.getqflist()):any(function(item)
        return item.bufnr == fast and item.lnum == 5 and item.text:find("sibling test ran", 1, true)
      end)
    end), "Delayed Go output did not publish the failing test in quickfix")
    release_stream.set()
    assert(vim.b[slow].ide_test_status == "TEST", "The fast run updated the slow run's status")
    assert(vim.fn.writefile({}, root .. "/slow/release") == 0)
    assert(vim.wait(7000, function() return vim.b[slow].ide_test_status == "TEST OK" end),
      "The slow test finished with stale status: " .. tostring(vim.b[slow].ide_test_status))
    assert(vim.b[slow].ide_test_counts.passed == 2 and vim.b[fast].ide_test_status == "TEST FAILED")
    print("Overlapping Go tests streamed live and reported independent final results")
  elseif mode == "test-output-order" then
    require("core.pack").load("neotest")
    local nio = require("nio")
    local integrated = require("neotest.client.strategies.integrated")
    local write, first = nio.uv.fs_write, true
    nio.uv.fs_write = function(...)
      if first then
        first = false
        nio.sleep(175)
      end
      return write(...)
    end
    local finished, failure
    nio.run(function()
      local process = integrated({ strategy = {}, command = { "python3", "-u", "-c", [[
import time
for index in range(1, 15):
    print(index)
    time.sleep(0.008)
time.sleep(0.35)
]] } })
      assert(process.result() == 0)
      local lines = require("neotest.lib").files.read_lines(process.output())
      assert(#lines == 14, "Integrated capture lost output: " .. table.concat(lines, " "))
      for index, line in ipairs(lines) do
        assert(tonumber(line) == index, "Integrated capture reordered output: " .. table.concat(lines, " "))
      end
    end, function(ok, err)
      finished = true
      if not ok then failure = err end
    end)
    local completed = vim.wait(6500, function() return finished end)
    nio.uv.fs_write = write
    assert(completed and not failure, failure or "Integrated capture did not finish")
    print("Neotest captured test output in arrival order during a delayed write")
  elseif mode == "test" or mode == "test-crate" then
    if vim.bo.filetype == "rust" then
      local buf = vim.api.nvim_get_current_buf()
      local params = { textDocument = { uri = vim.uri.from_buf(buf) } }
      assert(vim.wait(15000, function()
        local client = vim.lsp.get_clients({ bufnr = buf, name = "rust-analyzer" })[1]
        if not client then return false end
        local result = client:request_sync("experimental/runnables", params, 1000, buf)
        return result and type(result.result) == "table" and vim.iter(result.result):any(function(runnable)
          return runnable.label:find("square_works", 1, true) ~= nil
        end)
      end, 200), "rust-analyzer has not indexed the test fixture")
    end
    if mode == "test-crate" then
      vim.fn.maparg(vim.g.mapleader .. "tp", "n", false, true).callback()
    else
      require("neotest").run.run(vim.api.nvim_buf_get_name(0))
    end
    assert(vim.wait(20000, function()
      local status = vim.b.ide_test_status
      return status and status ~= "TEST"
    end, 25), "Test did not report a result")
    assert(vim.b.ide_test_status == "TEST OK", vim.b.ide_test_status)
    print(("Neotest %s passed for %s"):format(mode, vim.bo.filetype))
  elseif mode == "cargo-run" then
    local source = vim.api.nvim_get_current_buf()
    local sibling = vim.fn.bufadd(vim.fn.getcwd() .. "/other/src/main.rs")
    vim.bo[sibling].buflisted = true
    vim.fn.bufload(sibling)
    assert(vim.wait(12000, function()
      return #vim.lsp.get_clients({ bufnr = sibling, name = "rust-analyzer" }) == 1
        and #vim.lsp.get_clients({ bufnr = source, name = "rust-analyzer" }) == 1
    end), "rust-analyzer did not attach to both workspace members")
    require("core.pack").load("blink.cmp")
    local words = require("blink.cmp.config").sources.providers.buffer.opts.get_bufnrs()
    assert(words[1] == source and vim.tbl_contains(words, sibling), "Rust workspace completion excluded a sibling crate")
    for _, example in ipairs({
      { "Run --application-flag", "FEATURE=false; ARG=--application-flag" },
      { "Run -- --flag", "FEATURE=false; ARG=--flag" },
      { "Run --features smoke-feature -- --application-flag", "FEATURE=true; ARG=--application-flag" },
    }) do
      vim.cmd(example[1])
      local terminal = vim.api.nvim_get_current_buf()
      assert(vim.bo[terminal].buftype == "terminal"
        and vim.b[terminal].snacks_terminal.cwd == vim.fn.getcwd() .. "/app", "Cargo ran outside the selected package")
      assert(vim.wait(10000, function()
        -- A narrow terminal may wrap the program's single output line.
        local output = table.concat(vim.api.nvim_buf_get_lines(terminal, 0, -1, false))
        return output:find(example[2], 1, true)
      end), example[1] .. " did not produce " .. example[2] .. ": "
        .. table.concat(vim.api.nvim_buf_get_lines(terminal, 0, -1, false), "\n"))
      vim.cmd.buffer(source)
    end
    print("Cargo run selected the workspace member and separated Cargo options from application arguments")
  elseif mode == "python-switch" then
    local buf = vim.api.nvim_get_current_buf()
    local client
    assert(vim.wait(15000, function()
      client = vim.lsp.get_clients({ bufnr = buf, name = "basedpyright" })[1]
      return client ~= nil
    end), "Basedpyright did not attach")
    vim.o.columns = 180
    require("core.pack").load("lualine.nvim")
    local params = {
      textDocument = vim.lsp.util.make_text_document_params(buf),
      position = { line = 2, character = #"ide_smoke_dependency." },
    }
    local function check_environment(badge, wanted, stale)
      require("lualine").refresh({ force = true, place = { "statusline" } })
      local status = vim.api.nvim_eval_statusline(vim.o.statusline, { maxwidth = 180 }).str
      assert(status:find(badge, 1, true), "Missing interpreter badge in " .. status)
      assert(vim.wait(10000, function()
        local reply = client:request_sync("textDocument/completion", params, 1500, buf)
        if not reply or not reply.result then return false end
        local labels = {}
        for _, item in ipairs(reply.result.items or reply.result) do labels[item.label] = true end
        return labels[wanted] and not labels[stale]
      end, 200), "Basedpyright did not switch dependency completions to " .. badge)
    end
    check_environment("py:.venv", "square", "external_choice")
    vim.cmd("PythonInterpreter " .. vim.fn.fnameescape(vim.env.NVIM_SMOKE_PYTHON))
    check_environment("py:custom-env", "external_choice", "square")
    vim.cmd("PythonInterpreter!")
    check_environment("py:.venv", "square", "external_choice")
    print("Python interpreter selection and reset updated the statusline and live dependency completions")
  elseif mode == "python-run" then
    local python = require("languages.python")
    local root = python.root(vim.api.nvim_buf_get_name(0))
    local expected = vim.env.NVIM_SMOKE_PYTHON or root .. "/.venv/bin/python"
    assert(python.interpreter(root) == expected and python.tool(root, "python") == expected)
    assert(vim.b.ide_python_venv == "py:" .. vim.fs.basename(vim.fs.dirname(vim.fs.dirname(expected))),
      "Python statusline did not identify the selected project environment")
    vim.cmd.Run()
    local buf = vim.api.nvim_get_current_buf()
    assert(vim.bo[buf].buftype == "terminal", "Run did not open a terminal")
    local function output()
      return table.concat(vim.api.nvim_buf_get_lines(buf, 0, -1, false), "\n")
    end
    assert(vim.wait(10000, function()
      return output():find(expected, 1, true) ~= nil
    end), output())
    local job = vim.b[buf].terminal_job_id
    assert(vim.wait(3000, function() return vim.fn.jobwait({ job }, 0)[1] ~= -1 end), "Python did not exit")
    for _, terminal in ipairs(Snacks.terminal.list()) do
      if terminal.buf == buf then
        terminal:close()
        break
      end
    end
    print("Python run selected the project interpreter")
    vim.cmd.PythonRepl()
    local repl = vim.api.nvim_get_current_buf()
    local repl_job = assert(vim.b[repl].terminal_job_id)
    local function send(code, expected)
      vim.api.nvim_chan_send(repl_job, code .. "\n")
      assert(vim.wait(5000, function()
        return table.concat(vim.api.nvim_buf_get_lines(repl, 0, -1, false), "\n"):find(expected, 1, true)
      end), "Python REPL output missing: " .. expected)
    end
    send("import sys; print(sys.executable)", expected)
    send("repl_value = 41; print(repl_value)", "\n41")
    vim.cmd.PythonRepl()
    assert(vim.fn.bufwinid(repl) == -1, "Python REPL did not hide")
    vim.cmd.PythonRepl()
    assert(vim.api.nvim_get_current_buf() == repl and vim.b[repl].terminal_job_id == repl_job)
    send("print(repl_value * 7)", "\n287")
    vim.api.nvim_chan_send(repl_job, "exit()\n")
    assert(vim.wait(5000, function() return vim.fn.bufwinid(repl) == -1 end), "Python REPL did not close on exit")
    print("Python REPL reused the project interpreter and preserved state")
  else
    error("Missing smoke action")
  end
end

local ok, err = xpcall(check, debug.traceback)
if not ok then
  io.stderr:write(err .. "\n")
  vim.cmd("cquit 1")
end
vim.cmd("qa!")

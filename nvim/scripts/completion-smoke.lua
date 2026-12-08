local function fail(err)
  io.stderr:write(err .. "\n")
  vim.cmd("cquit 1")
end

local function guarded(callback)
  return function()
    local ok, err = xpcall(callback, debug.traceback)
    if not ok then fail(err) end
  end
end

local function eventually(predicate, message, callback)
  local deadline = vim.uv.hrtime() + 8e9
  local poll
  poll = guarded(function()
    if predicate() then
      callback()
    elseif vim.uv.hrtime() >= deadline then
      error(message)
    else
      vim.defer_fn(poll, 10)
    end
  end)
  poll()
end

local server = vim.env.NVIM_SMOKE_SERVER or "gopls"
local mode = vim.env.NVIM_SMOKE_COMPLETION_MODE
if mode == "snippet" then
  vim.bo.filetype = "lua"
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "local function run()", "  ", "end" })
  vim.api.nvim_win_set_cursor(0, { 2, 1 })
  vim.cmd.startinsert({ bang = true })
  vim.defer_fn(guarded(function()
    vim.api.nvim_input("f")
    eventually(function()
      return vim.api.nvim_get_current_line() == "  f"
    end, "The Lua snippet prefix did not enter the buffer", function()
      vim.api.nvim_input("ori")
    end)
    local cmp = require("blink.cmp")
    local candidate
    eventually(function()
      if not cmp.is_visible() then return false end
      for index, item in ipairs(cmp.get_items()) do
        if item.source_id == "snippets" and item.label == "fori" then
          candidate = index
          return true
        end
      end
    end, "Blink did not offer the Lua fori snippet", function()
      vim.api.nvim_input(("<C-j>"):rep(candidate) .. "<C-y>")
      local steps = {
        { "  for i, x in ipairs(t) do", "i", "index<Tab>" },
        { "  for index, x in ipairs(t) do", "x", "value<Tab>" },
        { "  for index, value in ipairs(t) do", "t", "items<S-Tab>" },
        { "  for index, value in ipairs(items) do", "value", "item<Tab>" },
        { "  for index, item in ipairs(items) do", "items", "<Tab>" },
      }
      local function fill(index)
        local step = steps[index]
        if not step then
          eventually(function()
            return vim.api.nvim_win_get_cursor(0)[1] == 3 and vim.api.nvim_get_mode().mode == "i"
          end, "Tab did not enter the indented loop body", function()
            local lines = vim.api.nvim_buf_get_lines(0, 0, -1, false)
            assert(vim.deep_equal(lines, {
              "local function run()", "  for index, item in ipairs(items) do", "    ", "  end", "end",
            }), vim.inspect(lines))
            print("Blink expanded a Lua snippet with native placeholder navigation and indentation")
            vim.cmd("qa!")
          end)
          return
        end
        eventually(function()
          return vim.snippet.active() and vim.api.nvim_get_mode().mode == "s"
            and vim.api.nvim_get_current_line() == step[1]
        end, "The snippet did not reach placeholder " .. step[2], function()
          vim.api.nvim_input(step[3])
          fill(index + 1)
        end)
      end
      fill(1)
    end)
  end), 0)
  return
end
if mode == "path" then
  local directory = vim.fn.tempname()
  vim.fn.mkdir(directory, "p")
  vim.fn.writefile({ "fixture" }, directory .. "/completion-probe.txt")
  vim.api.nvim_create_autocmd("VimLeavePre", {
    once = true,
    callback = function() vim.fn.delete(directory, "rf") end,
  })
  vim.cmd.edit(vim.fn.fnameescape(directory .. "/fixture.lua"))
  vim.cmd.startinsert()
  vim.defer_fn(guarded(function()
    vim.api.nvim_input('".')
    eventually(function()
      return vim.api.nvim_get_current_line() == '"."'
    end, "Typing the opening quote did not insert an autopair", function()
      vim.api.nvim_input("/")
    end)
    local cmp = require("blink.cmp")
    local candidate
    eventually(function()
      if not cmp.is_visible() then return false end
      for index, item in ipairs(cmp.get_items()) do
        if item.source_id == "path" and item.label == "completion-probe.txt" then
          candidate = index
          return true
        end
      end
    end, "Blink did not offer a path relative to the buffer outside the working directory", function()
      vim.api.nvim_input(("<C-j>"):rep(candidate) .. "<C-y>")
      eventually(function()
        return vim.api.nvim_get_current_line() == '"./completion-probe.txt"'
      end, "Accepting the path did not preserve the autopair closing quote", function()
        print("Blink completed a buffer-relative path inside an automatically paired string")
        vim.cmd("qa!")
      end)
    end)
  end), 0)
  return
end
if mode == "late-attach" then
  vim.cmd.file("blink-attach-fixture.cpp")
  vim.bo.filetype = "text"
  local buffer = vim.api.nvim_get_current_buf()
  vim.api.nvim_buf_set_lines(buffer, 0, -1, false, {
    "struct Probe { int server_member; };",
    "int main() {",
    "  Probe probe{};",
    "  return probe.common;",
    "}",
  })
  assert(#vim.lsp.get_clients({ bufnr = buffer }) == 0)
  assert(require("core.pack").load("blink.cmp"))
  local cmp = require("blink.cmp")
  local trigger = require("blink.cmp.completion.trigger")
  vim.defer_fn(guarded(function() vim.api.nvim_input("4G0f.a") end), 50)
  vim.defer_fn(function()
    eventually(function()
      return trigger.context and trigger.context.trigger.character == "."
    end, "Blink did not request completion at the member access", function()
      assert(not cmp.is_visible())
      assert(vim.lsp.start({
        name = "clangd",
        cmd = { "clangd", "--background-index=false" },
        get_language_id = function() return "cpp" end,
      }, { bufnr = buffer }))
      eventually(function()
        return cmp.is_menu_visible() and vim.iter(cmp.get_items()):any(function(item)
          return item.source_id == "lsp" and vim.trim(item.label) == "server_member"
        end)
      end, "Blink did not refresh the open query after clangd attached", function()
        assert(vim.api.nvim_get_current_line() == "  return probe.common;")
        print("Blink refreshed a member completion after clangd attached in Insert mode")
        vim.cmd("qa!")
      end)
    end)
  end, 0)
  return
end
local encoding = ({ ["cached-utf8"] = "utf-8", ["cached-utf16"] = "utf-16", ["cached-utf32"] = "utf-32" })[mode]
if encoding then
  local buffer = vim.api.nvim_get_current_buf()
  vim.cmd.file("encoding-fixture.txt")
  vim.bo.filetype = "text"
  local prefix, suffix = "\t_ = /* 🙂 */ ", " + 1234"
  local label = "café𐐷teria"
  vim.api.nvim_buf_set_lines(buffer, 0, -1, false, { "package main", "", "func main() {", prefix .. suffix, "}" })
  vim.api.nvim_win_set_cursor(0, { 4, #prefix })
  local requests = 0
  local id = assert(vim.lsp.start({
    name = "completion-encoding-fixture",
    cmd = function(dispatchers)
      local rpc, sequence, closing = {}, 0, false
      function rpc.request(method, params, reply, reply_received)
        local result
        if method == "initialize" then
          result = { capabilities = { positionEncoding = encoding, completionProvider = {} } }
        elseif method == "textDocument/completion" then
          requests = requests + 1
          local range = {
            start = { line = 3, character = vim.str_utfindex(prefix, encoding) },
            ["end"] = params.position,
          }
          local edit = encoding == "utf-32"
            and { newText = label, insert = range, replace = range }
            or { newText = label, range = range }
          result = { isIncomplete = false, items = { {
            label = label, kind = vim.lsp.protocol.CompletionItemKind.Variable, textEdit = edit,
          } } }
        end
        sequence = sequence + 1
        local request_id = sequence
        vim.schedule(function()
          if reply_received then reply_received(request_id) end
          reply(nil, result)
        end)
        return true, request_id
      end
      function rpc.terminate()
        closing = true
        dispatchers.on_exit(0, 0)
      end
      function rpc.notify(method)
        if method == "exit" then rpc.terminate() end
        return true
      end
      function rpc.is_closing() return closing end
      return rpc
    end,
  }, { bufnr = buffer }))
  assert(vim.wait(3000, function() return vim.lsp.get_client_by_id(id).initialized end), "Encoding fixture did not initialize")
  assert(vim.lsp.get_client_by_id(id).offset_encoding == encoding, "Encoding fixture did not negotiate " .. encoding)
  local function candidate()
    local cmp = package.loaded["blink.cmp"]
    local item = cmp and cmp.is_menu_visible() and cmp.get_items()[1]
    return item and item.label == label and item.source_id == "lsp" and item or nil
  end
  require("core.pack").load("blink.cmp")
  vim.defer_fn(function() vim.api.nvim_input("i") end, 20)
  eventually(function() return vim.fn.mode() == "i" end, "The fixture did not enter Insert mode", function()
    vim.defer_fn(function() vim.api.nvim_input("caf") end, 70)
  end)
  eventually(candidate, "No LSP item before typing the multibyte letters", function()
    local from = candidate().cursor_column
    local count = requests
    vim.api.nvim_input("é𐐷")
    local typed = prefix .. "café𐐷" .. suffix
    eventually(function()
      return vim.api.nvim_get_current_line() == typed and candidate()
    end, "The cached LSP item did not remain visible after Unicode input", function()
      assert(requests == count and candidate().cursor_column == from, "The fixture did not reuse its LSP response")
      vim.api.nvim_input("<C-y>")
      eventually(function()
        return vim.api.nvim_get_current_line() ~= typed
      end, "The cached LSP item was not accepted", function()
        local accepted = vim.api.nvim_get_current_line()
        assert(accepted == prefix .. label .. suffix, "Cached completion changed the surrounding text: " .. accepted)
        vim.api.nvim_input("<Esc>u")
        eventually(function() return vim.api.nvim_get_current_line() == typed end,
          "Undo did not restore the typed Unicode prefix", function()
            print("Cached " .. encoding .. " completion preserved the suffix and undid cleanly")
            vim.cmd("qa!")
          end)
      end)
    end)
  end)
  return
end
local rust_ready = false
if mode == "language" then
  if server == "rust-analyzer" then
    vim.api.nvim_create_autocmd("LspAttach", {
      callback = function(event)
        local client = vim.lsp.get_client_by_id(event.data.client_id)
        if client.name ~= server then return end
        local method = "experimental/serverStatus"
        local handler = client.handlers[method]
        client.handlers[method] = function(err, result, ctx, config)
          rust_ready = result and result.quiescent == true
          if handler then handler(err, result, ctx, config) end
        end
        return true
      end,
    })
  end
  vim.cmd.edit(vim.env.NVIM_SMOKE_FILE)
end
assert(vim.wait(15000, function()
  return #vim.lsp.get_clients({ bufnr = 0, name = server }) == 1
end), server .. " did not attach")
if mode == "semantic-brackets" or mode == "semantic-brackets-switch" or mode == "semantic-brackets-type" then
  local source = vim.api.nvim_get_current_buf()
  local other = vim.api.nvim_create_buf(false, true)
  local untouched = { "package other", "", "func run() {", "\treplace", "}" }
  vim.api.nvim_buf_set_lines(other, 0, -1, false, untouched)
  local client = vim.lsp.get_clients({ bufnr = source, name = "gopls" })[1]
  assert(vim.lsp.semantic_tokens.is_enabled({ bufnr = source, client_id = client.id }))
  vim.api.nvim_buf_set_lines(source, 0, -1, false, { "package main", "", "func main() {", "\t", "}" })
  vim.api.nvim_win_set_cursor(0, { 4, 0 })
  vim.api.nvim_input("Asqu")
  eventually(function() return vim.api.nvim_get_current_line() == "\tsqu" end,
    "Could not prepare the call prefix for semantic brackets", function()
    local brackets = require("blink.cmp.completion.brackets")
    local row, column = 3, #"\tsquare"
    -- Simulate accepting the name so the exact delivery of semantic tokens is controllable.
    vim.o.undolevels = vim.o.undolevels
    vim.api.nvim_buf_set_text(source, row, 1, row, #"\tsqu", { "square" })
    vim.api.nvim_win_set_cursor(0, { row + 1, column })
    local result = brackets.add_brackets_via_semantic_token({ mode = "default", bufnr = source }, "go", {
      client_id = client.id,
      textEdit = { range = { start = { line = row, character = 1 } }, newText = "square" },
    })
    local finished, added
    result:on_completion(function(value) finished, added = true, value end)
    local function send_token(buffer)
      vim.api.nvim_exec_autocmds("LspTokenUpdate", {
        buf = buffer,
        data = { client_id = client.id, token = {
          line = row, end_line = row, start_col = 1, end_col = column, type = "function",
        } },
      })
    end
    if mode == "semantic-brackets-switch" then
      vim.api.nvim_set_current_buf(other)
      vim.api.nvim_win_set_cursor(0, { row + 1, column })
      send_token(other)
    elseif mode == "semantic-brackets-type" then
      vim.api.nvim_input("(<Left>")
      eventually(function()
        return vim.api.nvim_get_current_line() == "\tsquare()" and vim.api.nvim_win_get_cursor(0)[2] == column
      end, "Autopairs did not insert parentheses and return the cursor to its original position", function()
        send_token(source)
      end)
    else
      send_token(source)
    end
    eventually(function() return finished end, "Semantic bracket resolution did not finish", function()
      local expected = mode == "semantic-brackets-switch" and "\tsquare" or "\tsquare()"
      assert(vim.api.nvim_buf_get_lines(source, row, row + 1, false)[1] == expected, "Incorrect source parentheses")
      assert(vim.deep_equal(vim.api.nvim_buf_get_lines(other, 0, -1, false), untouched),
        "A delayed semantic token edited an unrelated buffer")
      assert(added == (mode == "semantic-brackets"), "The wrong semantic bracket result was reported")
      if mode == "semantic-brackets" then
        vim.api.nvim_input("<Esc>u")
        eventually(function() return vim.api.nvim_get_current_line() == "\tsqu" end,
          "One undo did not remove both completion and semantic brackets", function()
          print("Semantic brackets joined the completion's undo step")
          vim.cmd("qa!")
        end)
      else
        print("Semantic bracket resolution passed (" .. mode .. ")")
        vim.cmd("qa!")
      end
    end)
  end)
  return
end
if mode == "go-switch-during-accept" or mode == "go-switch-before-timeout" or mode == "go-type-during-accept" then
  local source = vim.api.nvim_get_current_buf()
  local other = vim.api.nvim_create_buf(false, true)
  local continued_typing = mode == "go-type-during-accept"
  local source_lines = { "package main", "", "func main() {", "\t", "}" }
  local other_lines = { "Keep this buffer unchanged", "", "An unrelated document", "", "End" }
  vim.api.nvim_buf_set_lines(source, 0, -1, false, source_lines)
  vim.api.nvim_buf_set_lines(other, 0, -1, false, other_lines)
  vim.api.nvim_win_set_cursor(0, { 4, 0 })
  local client = vim.lsp.get_clients({ bufnr = source, name = "gopls" })[1]
  -- gopls supplies complete items. Emulate a server that also resolves them.
  client.server_capabilities.completionProvider.resolveProvider = true
  local request = client.request
  local released = false
  local accept_events = 0
  vim.api.nvim_create_autocmd("User", {
    pattern = "BlinkCmpAccept",
    callback = function() accept_events = accept_events + 1 end,
  })
  function client:request(method, params, handler, buffer)
    if method ~= "completionItem/resolve" then
      return request(self, method, params, handler, buffer)
    end
    vim.defer_fn(function()
      if continued_typing then
        vim.api.nvim_input("X")
      else
        vim.api.nvim_set_current_buf(other)
      end
      vim.defer_fn(function()
        handler(nil, params)
        released = true
      end, mode == "go-switch-before-timeout" and 150 or 20)
    end, 20)
    return true
  end
  vim.defer_fn(guarded(function()
    vim.api.nvim_input("Afmt.Printl")
    eventually(function()
      local cmp = package.loaded["blink.cmp"]
      local first = cmp and cmp.is_menu_visible() and cmp.get_items()[1]
      return first and first.source_id == "lsp" and first.label == "Println"
    end, "gopls did not offer Println before resolve", function()
      vim.api.nvim_input("<C-y>")
      eventually(function() return released end, "Blink did not resolve the accepted item", function()
        vim.defer_fn(guarded(function()
          source_lines[4] = continued_typing and "\tfmt.PrintlX" or "\tfmt.Printl"
          assert(vim.deep_equal(vim.api.nvim_buf_get_lines(source, 0, -1, false), source_lines),
            "A stale completion edited the old source buffer")
          assert(vim.deep_equal(vim.api.nvim_buf_get_lines(other, 0, -1, false), other_lines),
            "A stale completion edited the newly focused buffer")
          assert(accept_events == 0, "Blink reported a canceled completion as accepted")
          print("A stale completion was canceled (" .. mode .. ")")
          vim.cmd("qa!")
        end), 150)
      end)
    end)
  end), 0)
  return
end
if mode == "go-autoimport" then
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "package main", "", "func main() {", "\t", "}" })
  vim.api.nvim_win_set_cursor(0, { 4, 0 })
  vim.defer_fn(guarded(function()
    vim.api.nvim_input("Afmt.Printl")
    local candidate
    eventually(function()
      local cmp = package.loaded["blink.cmp"]
      if not cmp or not cmp.is_visible() then return false end
      for index, item in ipairs(cmp.get_items()) do
        if item.source_id == "lsp" and item.label == "Println" then
          candidate = index
          return true
        end
      end
    end, "gopls did not offer fmt.Println before fmt was imported", function()
      vim.api.nvim_input(("<C-j>"):rep(candidate) .. "<C-y>")
      eventually(function()
        local contents = table.concat(vim.api.nvim_buf_get_lines(0, 0, -1, false), "\n")
        return contents:find('import "fmt"', 1, true) and contents:find("fmt.Println(", 1, true)
      end, "Accepting fmt.Println did not insert both the call and its import", function()
        assert(vim.snippet.active(), "gopls completion did not activate the call placeholder")
        vim.api.nvim_input("<Esc>u")
        eventually(function()
          return vim.deep_equal(vim.api.nvim_buf_get_lines(0, 0, -1, false),
            { "package main", "", "func main() {", "\tfmt.Printl", "}" }) and not vim.snippet.active()
        end, "One undo did not remove both the import and call expansion", function()
          print("Blink accepted an unimported Go symbol and undid its import and call snippet together")
          vim.cmd("qa!")
        end)
      end)
    end)
  end), 0)
  return
end
if mode == "language" then
  if server == "rust-analyzer" then
    assert(vim.wait(15000, function() return rust_ready end), "rust-analyzer did not finish loading its workspace")
  end
  vim.cmd.normal({ "G$", bang = true })
  assert(vim.fn.search("\\<square\\>", "bW") > 0, "Missing square call")
  local client = vim.lsp.get_clients({ bufnr = 0, name = server })[1]
  local position = vim.lsp.util.make_position_params(0, client.offset_encoding)
  if vim.env.NVIM_SMOKE_DEFINITION then
    local expected = vim.uri.from_fname(vim.env.NVIM_SMOKE_DEFINITION)
    assert(vim.wait(15000, function()
      local reply = client:request_sync("textDocument/definition", position, 1000, 0)
      return reply and type(reply.result) == "table" and vim.iter(reply.result):any(function(location)
        return (location.uri or location.targetUri) == expected
      end)
    end, 200), "The language server did not resolve the symbol from the project environment")
  end
  position.position.character = position.position.character + #"squ"
  assert(vim.wait(15000, function()
    -- A definition can resolve before rust-analyzer starts serving completion.
    local reply = client:request_sync("textDocument/completion", position, 1000, 0)
    local result = reply and reply.result
    return type(result) == "table" and vim.iter(result.items or result):any(function(item)
      return item.label:match("^%s*square")
    end)
  end, 200), server .. " did not provide completion for the fixture")
  local cursor = vim.api.nvim_win_get_cursor(0)
  local original_line = vim.api.nvim_get_current_line()
  local old_name = server == "gopls" and "oldName" or ""
  vim.api.nvim_buf_set_text(0, cursor[1] - 1, cursor[2], cursor[1] - 1, cursor[2] + #"square", { old_name })
  vim.api.nvim_win_set_cursor(0, cursor)
  vim.cmd.startinsert()
  vim.defer_fn(guarded(function()
    assert(vim.wait(5000, function()
      return vim.api.nvim_get_mode().mode == "i" and vim.fn.maparg("<C-y>", "i") ~= ""
    end, 10), "Blink did not finish Insert-mode setup")
    local started = vim.uv.hrtime()
    vim.api.nvim_input("squ")
    local cmp = require("blink.cmp")
    local candidate
    eventually(function()
      if cmp.is_visible() then
        for index, item in ipairs(cmp.get_items()) do
          if item.source_id == "lsp" and item.label:match("^%s*square") then
            candidate = index
            return true
          end
        end
      end
    end, server .. " did not offer square in the Blink menu", function()
      local elapsed = (vim.uv.hrtime() - started) / 1e6
      vim.api.nvim_input(("<C-j>"):rep(candidate) .. "<C-y>")
      eventually(function()
        return vim.api.nvim_get_current_line() == original_line
      end, "Ctrl-y did not restore the complete call: " .. server, function()
        print(("%s Blink completion accepted in existing call (candidate %.1f ms)"):format(server, elapsed))
        local typed = original_line:sub(1, cursor[2]) .. "squ" .. old_name .. original_line:sub(cursor[2] + #"square" + 1)
        vim.api.nvim_input("<Esc>u")
        eventually(function()
          return vim.api.nvim_get_current_line() == typed
        end, "Undo did not restore the prefix typed in the existing call", function()
          vim.cmd("qa!")
        end)
      end)
    end)
  end), 0)
  return
end
if mode == "project-words" then
  local project = vim.fn.getcwd()
  local other = vim.fs.joinpath(vim.fs.dirname(project), "other-go")
  vim.fn.mkdir(other, "p")
  vim.fn.writefile({ "module example.com/other", "", "go 1.22" }, other .. "/go.mod")
  local function load_word(path, word)
    vim.fn.writefile({ "package main", "// " .. word }, path)
    local buf = vim.fn.bufadd(path)
    vim.bo[buf].buflisted = true
    vim.fn.bufload(buf)
    assert(vim.bo[buf].filetype == "go")
    return buf
  end
  load_word(project .. "/same-project.go", "square_hidden_fixture")
  load_word(other .. "/other-project.go", "square_foreign_fixture")
  local nested = project .. "/nested"
  vim.fn.mkdir(nested, "p")
  local nested_buf = load_word(nested .. "/file.go", "square_nested_fixture")
  require("core.pack").load("blink.cmp")
  local buffers = require("blink.cmp.config").sources.providers.buffer.opts.get_bufnrs
  assert(vim.tbl_contains(buffers(), nested_buf), "Nested file did not initially share the project")
  local manifest = vim.fn.bufadd(nested .. "/go.mod")
  vim.fn.bufload(manifest)
  vim.api.nvim_buf_set_lines(manifest, 0, -1, false, { "module example.com/nested", "", "go 1.22" })
  vim.api.nvim_buf_call(manifest, function() vim.cmd.write() end)
  assert(not vim.tbl_contains(buffers(), nested_buf), "New module did not invalidate cached completion scope")
  local nonmember = project .. "/nonmember"
  vim.fn.mkdir(nonmember, "p")
  vim.fn.writefile({ "module example.com/nonmember", "", "go 1.22" }, nonmember .. "/go.mod")
  local nonmember_buf = load_word(nonmember .. "/file.go", "square_nonmember_fixture")
  local work = vim.fn.bufadd(project .. "/go.work")
  vim.fn.bufload(work)
  vim.api.nvim_buf_set_lines(work, 0, -1, false, { "go 1.22", "", "use (", "  .", "  ./nested", ")" })
  vim.api.nvim_buf_call(work, function() vim.cmd.write() end)
  assert(vim.wait(5000, function() return vim.tbl_contains(buffers(), nested_buf) end),
    "Go workspace did not share buffer words across its declared modules")
  assert(not vim.tbl_contains(buffers(), nonmember_buf), "Go workspace included an undeclared module")
  local function edit_workspace(flag)
    local result = vim.system({ "go", "work", "edit", flag }, { cwd = project, text = true }):wait(5000)
    assert(result.code == 0, result.stderr)
  end
  edit_workspace("-dropuse=./nested")
  assert(vim.wait(5000, function() return not vim.tbl_contains(buffers(), nested_buf) end),
    "Removing a module externally did not invalidate completion scope")
  edit_workspace("-use=./nested")
  assert(vim.wait(5000, function() return vim.tbl_contains(buffers(), nested_buf) end),
    "Re-adding a module externally did not restore completion scope")
end
local pending = {}
local release = false
if mode == "slow-lsp" then
  local client = vim.lsp.get_clients({ bufnr = 0, name = "gopls" })[1]
  local request = client.request
  client.request = function(self, method, params, handler, bufnr)
    if method ~= "textDocument/completion" then
      return request(self, method, params, handler, bufnr)
    end
    return request(self, method, params, function(...)
      if release then
        handler(...)
      else
        local args = { n = select("#", ...), ... }
        pending[#pending + 1] = function() handler(unpack(args, 1, args.n)) end
      end
    end, bufnr)
  end
end
local prefix = "func completionProbe() { _ = "
if mode == "first-input" and vim.env.NVIM_BENCH_WARM_COMPLETION_SERVER == "1" then
  local client = vim.lsp.get_clients({ bufnr = 0, name = server })[1]
  vim.cmd.normal({ "G$", bang = true })
  assert(vim.fn.search("\\<square\\>", "bW") > 0, "Missing Go warmup call")
  local params = vim.lsp.util.make_position_params(0, client.offset_encoding)
  params.position.character = params.position.character + #"squ"
  assert(vim.wait(10000, function()
    local response = client:request_sync("textDocument/completion", params, 2000, 0)
    local result = response and response.result
    return type(result) == "table" and vim.iter(result.items or result):any(function(item)
      return item.label == "square"
    end)
  end, 100), "gopls did not answer the completion warmup")
end
vim.api.nvim_buf_set_lines(0, -1, -1, false, {
  "// square_draft is a local buffer word.",
  prefix .. (mode == "undo" and " + 1" or ""),
  "}",
})
vim.api.nvim_win_set_cursor(0, { vim.api.nvim_buf_line_count(0) - 1, mode == "undo" and #prefix or 0 })
if mode == "first-input" then
  vim.defer_fn(guarded(function()
    assert(vim.fn.maparg("<C-y>", "i") == "", "Blink had already mapped Insert-mode input")
    local benchmark = vim.env.NVIM_BENCH_FEATURE == "completion-result"
    local sent, received
    if benchmark then
      local client = vim.lsp.get_clients({ bufnr = 0, name = server })[1]
      local request = client.request
      client.request = function(self, method, params, handler, bufnr)
        if method ~= "textDocument/completion" then return request(self, method, params, handler, bufnr) end
        local requested = vim.uv.hrtime()
        return request(self, method, params, function(err, result, ...)
          if type(result) == "table" and vim.iter(result.items or result):any(function(item)
            return item.label == "square"
          end) then
            sent, received = requested, vim.uv.hrtime()
          end
          handler(err, result, ...)
        end, bufnr)
      end
    end
    local started = vim.uv.hrtime()
    vim.api.nvim_input("Asqu")
    eventually(function()
      local cmp = package.loaded["blink.cmp"]
      return cmp and cmp.is_visible() and vim.iter(cmp.get_items()):any(function(item)
        return item.source_id == "lsp" and item.label == "square"
      end)
    end, "Rapid input on first entering Insert mode did not trigger LSP completion", function()
      assert(vim.api.nvim_get_current_line() == prefix .. "squ", "First completion changed the typed prefix")
      if benchmark then
        assert(sent and received, "No timed response contained the Go candidate")
        local shown = vim.uv.hrtime()
        io.stdout:write(("IDE_FEATURE_MS=%.4f\nIDE_INPUT_TO_REQUEST_MS=%.4f\nIDE_LSP_ROUNDTRIP_MS=%.4f\nIDE_REPLY_TO_MENU_MS=%.4f\n")
          :format((shown - started) / 1e6, (sent - started) / 1e6, (received - sent) / 1e6, (shown - received) / 1e6))
      else
        print("Blink handled the first Insert-mode input without waiting for setup")
      end
      vim.cmd("qa!")
    end)
  end), 0)
  return
end
vim.cmd.startinsert({ bang = mode ~= "undo" })

vim.defer_fn(guarded(function()
  assert(vim.api.nvim_get_mode().mode:sub(1, 1) == "i", vim.api.nvim_get_mode().mode)
  local cmp = require("blink.cmp")
  local start = vim.uv.hrtime()
  local first_visible
  vim.api.nvim_input("squ")
  if mode == "project-words" then
    eventually(function()
      if not cmp.is_visible() then return false end
      return vim.iter(cmp.get_items()):any(function(item)
        return item.source_id == "buffer" and item.label == "square_hidden_fixture"
      end) and vim.iter(cmp.get_items()):any(function(item)
        return item.source_id == "buffer" and item.label == "square_nested_fixture"
      end)
    end, "A loaded hidden buffer from the same Go project did not contribute words", function()
      assert(not vim.iter(cmp.get_items()):any(function(item)
        return item.label == "square_foreign_fixture" or item.label == "square_nonmember_fixture"
      end),
        "A buffer word leaked from a different Go project")
      print("Buffer completion includes hidden project files and excludes other projects")
      vim.cmd("qa!")
    end)
    return
  end
  if mode == "slow-lsp" then
    local local_index
    eventually(function()
      if cmp.is_visible() then
        for index, item in ipairs(cmp.get_items()) do
          if item.label == "square_draft" and item.source_id == "buffer" then
            local_index = index
            return true
          end
        end
      end
    end, "Buffer suggestion did not appear while the LSP response was held", function()
      assert(not cmp.get_selected_item(), "Buffer suggestion was already selected")
      vim.api.nvim_input(("<C-j>"):rep(local_index))
      eventually(function()
        local selected = cmp.get_selected_item()
        return selected and selected.label == "square_draft"
      end, "Could not select the local word while waiting for LSP", function()
        release = true
        for _, callback in ipairs(pending) do callback() end
        eventually(function()
          local first = cmp.get_items()[1]
          return first and first.label == "square" and first.source_id == "lsp"
        end, "The late LSP result did not join the existing menu", function()
          local selected = cmp.get_selected_item()
          assert(selected and selected.label == "square_draft", "The late LSP result displaced an explicit selection")
          local menu = vim.iter(vim.api.nvim_list_wins()):find(function(win)
            return vim.bo[vim.api.nvim_win_get_buf(win)].filetype == "blink-cmp-menu"
          end)
          local lines = vim.api.nvim_buf_get_lines(vim.api.nvim_win_get_buf(assert(menu)), 0, -1, false)
          assert(vim.iter(lines):any(function(line) return line:match("square_draft%s+Buffer") end),
            "Completion did not distinguish the buffer word from LSP results")
          vim.api.nvim_input("<C-y>")
          eventually(function()
            return vim.api.nvim_get_current_line():find("square_draft", 1, true)
          end, "Ctrl-y did not accept the selected local word", function()
            print("Local completion appeared during a delayed LSP response and preserved explicit selection")
            vim.cmd("qa!")
          end)
        end)
      end)
    end)
    return
  end
  eventually(function()
    if not cmp.is_visible() then return false end
    first_visible = first_visible or (vim.uv.hrtime() - start) / 1e6
    local found = {}
    for _, item in ipairs(cmp.get_items()) do
      if item.label == "square" and item.source_id == "lsp" then found.lsp = true end
      if item.label == "square_draft" and item.source_id == "buffer" then found.buffer = true end
    end
    return found.lsp and found.buffer
  end, "Typing squ did not show the LSP symbol and local buffer word together", function()
    local elapsed = (vim.uv.hrtime() - start) / 1e6
    local first = cmp.get_items()[1]
    assert(first.label == "square" and first.source_id == "lsp",
      ("Expected the LSP symbol first, got %s from %s"):format(first.label, first.source_id))
    assert(not cmp.get_selected_item(), "Typing must leave the item unselected")
    if mode == "manual" then
      vim.api.nvim_input("<C-e>")
      eventually(function() return not cmp.is_visible() end, "Completion did not dismiss", function()
        vim.api.nvim_input("<C-space>")
        eventually(function()
          local first = cmp.is_visible() and cmp.get_items()[1]
          return first and first.source_id == "lsp" and first.label == "square"
        end, "Ctrl-Space did not reopen completion with the Go result", function()
          vim.api.nvim_input("<C-space>")
          eventually(cmp.is_documentation_visible, "Ctrl-Space did not open documentation for the first item", function()
            assert(cmp.get_selected_item().label == "square")
            assert(vim.api.nvim_get_current_line() == prefix .. "squ", "Manual documentation inserted a suggestion")
            vim.api.nvim_input("<C-space>")
            eventually(function() return not cmp.is_documentation_visible() end, "Ctrl-Space did not hide documentation", function()
              assert(cmp.is_visible(), "Toggling documentation dismissed completion")
              print("Ctrl-Space reopened completion, previewed its first result, and hid documentation")
              vim.cmd("qa!")
            end)
          end)
        end)
      end)
      return
    end
    if mode == "dismiss" then
      vim.api.nvim_input("<C-e>")
      eventually(function() return not cmp.is_visible() end, "Ctrl-e did not dismiss completion", function()
        assert(vim.api.nvim_get_current_line():match("squ%s*$"), "Dismissing completion changed the typed text")
        print("Ctrl-e dismissed the open completion menu without changing text")
        vim.api.nvim_input("<BS>")
        eventually(function()
          return cmp.is_visible() and vim.iter(cmp.get_items()):any(function(item)
            return item.source_id == "lsp" and item.label == "square"
          end)
        end, "Backspacing into a keyword did not reopen LSP completion", function()
          assert(vim.api.nvim_get_current_line():match("sq%s*$"), "Reopening completion changed the corrected prefix")
          print("Backspace reopened LSP completion for the shorter prefix")
          vim.cmd("qa!")
        end)
      end)
      return
    end
    if mode == "docs" then
      vim.api.nvim_input("<C-j>")
      eventually(cmp.is_documentation_visible, "Selecting the LSP result did not open its documentation", function()
        assert(cmp.get_selected_item().label == "square")
        local function border_color()
          return vim.api.nvim_get_hl(0, { name = "FloatBorder", link = false }).fg
        end
        local before = assert(border_color())
        local theme = vim.o.background == "light" and "onedark" or "ayu_light"
        vim.cmd.colorscheme("base46-" .. theme)
        eventually(function()
          return cmp.is_visible() and cmp.is_documentation_visible()
        end, "Completion floats did not remain usable after switching themes", function()
          assert(border_color() ~= before, "Switching Base46 themes did not update the float border color")
          for _, group in ipairs({ "BlinkCmpMenuBorder", "BlinkCmpDocBorder", "BlinkCmpSignatureHelpBorder" }) do
            assert(vim.api.nvim_get_hl(0, { name = group }).link == "FloatBorder", group .. " lost its Base46 link")
          end
          assert(cmp.get_selected_item().label == "square", "Theme switch displaced the selected completion")
          print("Blink menu and documentation stayed open with updated Base46 colors")
          vim.cmd("qa!")
        end)
      end)
      return
    end
    local row = vim.api.nvim_win_get_cursor(0)[1]
    local enter = mode == "enter"
    if mode == "undo" then
      assert(first.insertTextFormat == vim.lsp.protocol.InsertTextFormat.Snippet, "gopls did not return a function snippet")
    end
    vim.api.nvim_input(enter and "<CR>" or "<C-y>")
    eventually(function()
      if enter then return vim.api.nvim_win_get_cursor(0)[1] == row + 1 end
      return vim.api.nvim_get_current_line():find("square", 1, true)
    end, enter and "Enter did not insert a newline" or "Ctrl-y did not accept the first candidate", function()
      if enter then
        local previous = vim.api.nvim_buf_get_lines(0, row - 1, row, false)[1]
        assert(previous:match("squ%s*$"), "Enter changed the typed completion prefix")
        print("Enter preserved the unselected prefix and inserted a newline")
      else
        if mode == "undo" then
          assert(vim.api.nvim_get_current_line():match(" %+ 1$"), "Completion changed the expression following the cursor")
          vim.api.nvim_input("<Esc>u")
          eventually(function()
            return vim.api.nvim_get_current_line() == prefix .. "squ + 1"
          end, "Undo did not restore the typed prefix and suffix", function()
            print("Completion preserved the following expression and undid separately from the typed prefix")
            vim.cmd("qa!")
          end)
          return
        end
        eventually(cmp.is_signature_visible, "Signature help did not open after completing a function", function()
          dofile(vim.env.NVIM_SMOKE_CONFIG .. "/scripts/statusline-sample.lua")("Insert mode after completion")
          print(("Blink showed LSP and buffer suggestions in %.1f ms (first menu %.1f ms)"):format(elapsed, first_visible))
          print("Ctrl-y accepted the LSP result and showed its signature")
          vim.cmd("qa!")
        end)
        return
      end
      vim.cmd("qa!")
    end)
  end)
end), 0)

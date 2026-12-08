local function step(check, message, next_step)
  local deadline = vim.uv.hrtime() + 5e9
  local function poll()
    local ok, err = xpcall(function()
      if check() then
        next_step()
      elseif vim.uv.hrtime() < deadline then
        vim.defer_fn(poll, 10)
      else
        error(message)
      end
    end, debug.traceback)
    if not ok then
      io.stderr:write(err .. "\n")
      vim.cmd("cquit 1")
    end
  end
  vim.defer_fn(poll, 0)
end

local function row()
  return vim.api.nvim_win_get_cursor(0)[1]
end

local mode = vim.env.NVIM_SMOKE_COMPLETION_MODE
if mode == "first-insert" or mode == "first-insert-after-cmdline" then
  vim.cmd.enew()
  vim.bo.filetype = "text"
  local candidate = "probe_buffer_candidate"
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { candidate, "" })
  vim.api.nvim_win_set_cursor(0, { 2, 0 })
  local pack = require("core.pack")
  assert(not pack.is_loaded("blink.cmp") and not pack.is_loaded("nvim-autopairs"),
    "The Insert plugins were loaded before any editing input")
  local enters = 0
  vim.api.nvim_create_autocmd("InsertEnter", {
    callback = function() enters = enters + 1 end,
  })

  local function enter_insert()
    vim.api.nvim_input("i(")
    step(function()
      return vim.fn.mode() == "i" and vim.api.nvim_get_current_line() ~= ""
    end, "The first Insert keystroke did not arrive", function()
      assert(vim.api.nvim_get_current_line() == "()", "Autopairs missed the first Insert keystroke")
      vim.api.nvim_input("<CR>")
      step(function()
        return vim.api.nvim_buf_line_count(0) == 4
      end, "Enter did not open the pair across lines on first use", function()
        vim.api.nvim_input("prob")
        step(function()
          local cmp = package.loaded["blink.cmp"]
          local first = cmp and cmp.is_menu_visible() and cmp.get_items()[1]
          return first and first.label == candidate and first.source_id == "buffer"
        end, "The first Insert session did not offer buffer completion", function()
          assert(vim.api.nvim_get_current_line():match("^%s*prob$"), "Showing the menu changed the typed prefix")
          vim.api.nvim_input("<C-y>")
          step(function()
            return vim.trim(vim.api.nvim_get_current_line()) == candidate
          end, "Ctrl-y did not accept completion in the first Insert session", function()
            assert(enters == 1, "One Insert entry fired " .. enters .. " InsertEnter events")
            print("First Insert entry fired once, paired the first key, handled Enter, and accepted buffer completion")
            vim.cmd("qa!")
          end)
        end)
      end)
    end)
  end

  if mode == "first-insert" then
    vim.defer_fn(enter_insert, 0)
  else
    vim.defer_fn(function() vim.api.nvim_input(":") end, 0)
    step(function()
      return vim.fn.getcmdtype() == ":" and pack.is_loaded("blink.cmp")
    end, "The command line did not load Blink", function()
      assert(not pack.is_loaded("nvim-autopairs"), "The command line loaded autopairs")
      vim.api.nvim_input("<Esc>")
      step(function() return vim.fn.mode() == "n" end, "Command line did not close", enter_insert)
    end)
  end
elseif mode == "insert-burst" or mode == "cmdline-burst" then
  local command = mode == "cmdline-burst"
  local candidate = command and "blink_path_fixture.txt" or "probe_buffer_candidate"
  vim.cmd.enew()
  vim.bo.filetype = "text"
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "probe_buffer_candidate", "" })
  vim.api.nvim_win_set_cursor(0, { 2, 0 })
  assert(not package.loaded["blink.cmp"], "Blink loaded before the first input batch")
  local function text()
    return command and vim.fn.getcmdline() or vim.api.nvim_get_current_line()
  end
  local prefix = command and "edit ./blink_path_fi" or "prob"
  vim.defer_fn(function() vim.api.nvim_input((command and ":" or "i") .. prefix) end, 0)
  step(function()
    local cmp = package.loaded["blink.cmp"]
    local first = cmp and cmp.is_menu_visible() and cmp.get_items()[1]
    return first and first.label == candidate
  end, "Blink missed text typed in the same batch as the mode entry", function()
    assert(text() == prefix, "Opening the menu changed the typed prefix")
    vim.api.nvim_input("<C-y>")
    step(function() return vim.trim(text()):sub(-#candidate) == candidate end,
      "Ctrl-y did not accept completion from the first input batch", function()
        print("Blink offered and accepted completion for the first " .. (command and "command" or "Insert") .. " input batch")
        vim.cmd("qa!")
      end)
  end)
elseif mode == "plugin-cmdline" then
  local pack = require("core.pack")
  assert(not pack.is_loaded("trouble.nvim"), "Trouble loaded before the first command")
  vim.defer_fn(function() vim.api.nvim_input(":") end, 0)
  step(function()
    return vim.fn.getcmdtype() == ":" and vim.fn.maparg("<C-y>", "c") ~= ""
  end, "Blink did not install command-line mappings on first use", function()
    vim.api.nvim_input("Trouble diag")
  end)
  step(function()
    local cmp = package.loaded["blink.cmp"]
    local first = cmp and cmp.is_menu_visible() and cmp.get_items()[1]
    return first and first.label == "diagnostics"
  end, "Blink did not display Trouble's first-use diagnostics completion", function()
    assert(pack.is_loaded("trouble.nvim"), "The native package loader did not configure Trouble")
    vim.api.nvim_input("<C-y>")
    step(function()
      return vim.fn.getcmdline():match("^Trouble diagnostics%s*$")
    end, "Blink did not accept Trouble's diagnostics argument", function()
      vim.api.nvim_input("<Esc>")
      print("Blink offered and accepted Trouble's argument on first use")
      vim.cmd("qa!")
    end)
  end)
elseif mode == "cmdline" then
  local invoked = false
  local enters = 0
  vim.api.nvim_create_autocmd("CmdlineEnter", {
    callback = function() enters = enters + 1 end,
  })
  vim.api.nvim_create_user_command("CompletionProbe", function(opts)
    assert(opts.args == "", "Enter changed the explicitly typed command")
    invoked = true
  end, { nargs = "?" })
  vim.api.nvim_create_user_command("CompletionProbeOther", function()
    error("Enter executed an unselected candidate")
  end, {})
  vim.fn.histadd("search", "previous_search")
  vim.defer_fn(function() vim.api.nvim_input("/<Up>") end, 0)
  step(function()
    return vim.fn.getcmdtype() == "/" and vim.fn.getcmdline() == "previous_search"
  end, "Search history was unavailable on first use", function()
    assert(not package.loaded["blink.cmp"], "Opening a search prompt loaded Blink")
    assert(enters == 1, "One search entry fired " .. enters .. " CmdlineEnter events")
    vim.api.nvim_input("<Esc>:")
  end)
  step(function()
    return vim.fn.getcmdtype() == ":" and vim.fn.maparg("<C-y>", "c") ~= ""
  end, "Blink did not install command-line mappings on first use", function()
    vim.api.nvim_input("CompletionProbe")
  end)
  step(function()
    local cmp = package.loaded["blink.cmp"]
    return vim.fn.getcmdline() == "CompletionProbe" and cmp and cmp.is_visible()
  end, "Command-line completion did not appear on first use", function()
    assert(not require("blink.cmp").get_selected_item(), "Command-line item was preselected")
    vim.api.nvim_input("<Left>")
    step(function()
      return vim.fn.getcmdpos() == #"CompletionProbe"
    end, "Left did not move the cursor within the command", function()
      assert(vim.fn.getcmdline() == "CompletionProbe", "Moving the cursor changed the typed command")
      vim.api.nvim_input("<Right>")
      step(function()
        return vim.fn.getcmdpos() == #"CompletionProbe" + 1
      end, "Right did not move the cursor within the command", function()
        vim.api.nvim_input("<CR>")
      end)
    end)
    step(function() return invoked end, "Enter did not execute the typed command", function()
      assert(enters == 2, "Search and the first command fired " .. enters .. " CmdlineEnter events")
      vim.api.nvim_input(":edit ./blink_path_fi")
      step(function()
        local cmp = require("blink.cmp")
        return cmp.is_visible() and vim.iter(cmp.get_items()):any(function(item)
          return item.label:find("blink_path_fixture.txt", 1, true)
        end)
      end, "Command-line path completion did not find the fixture", function()
        vim.api.nvim_input("<C-y>")
        step(function()
          return vim.fn.getcmdline():find("blink_path_fixture.txt", 1, true)
        end, "Ctrl-y did not insert the selected path", function()
          vim.api.nvim_input("<CR>")
        end)
        step(function()
          return vim.fn.expand("%:t") == "blink_path_fixture.txt"
        end, "The accepted path did not open", function()
          print("Command-line completion preserved cursor movement and Enter, and accepted a local file path")
          vim.cmd("qa!")
        end)
      end)
    end)
  end)
elseif mode == "compose" then
  step(function()
    return #vim.lsp.get_clients({ bufnr = 0, name = "docker_compose_language_service" }) == 1
  end, "Compose server did not attach", function()
    vim.api.nvim_win_set_cursor(0, { 3, 0 })
    vim.api.nvim_input("Aima")
    step(function()
      local cmp = require("blink.cmp")
      local first = cmp.is_menu_visible() and cmp.get_items()[1]
      return first and first.source_id == "lsp" and first.label:match("^image:?$")
    end, "Blink did not rank Compose's image property first", function()
      assert(vim.api.nvim_get_current_line() == "    ima", "Completion changed the unaccepted prefix")
      vim.api.nvim_input("<C-y>")
      step(function()
        return vim.api.nvim_get_current_line():match("^    image:")
      end, "Ctrl-y did not insert the Compose image property", function()
        assert(vim.snippet.active(), "The Compose suggestion did not activate its snippet placeholder")
        vim.api.nvim_input("<Esc>u")
        step(function()
          return vim.api.nvim_get_current_line() == "    ima" and not vim.snippet.active()
        end, "Undo did not remove the Compose snippet while preserving its typed prefix", function()
          print("Compose completion inserted a snippet and undo restored the typed prefix")
          vim.cmd("qa!")
        end)
      end)
    end)
  end)
elseif mode == "typescript" then
  local buf = vim.api.nvim_get_current_buf()
  local server = assert(vim.env.NVIM_SMOKE_TYPESCRIPT_SERVER)
  step(function()
    return #vim.lsp.get_clients({ bufnr = buf, name = server, method = "textDocument/completion" }) == 1
  end, server .. " did not attach", function()
    vim.api.nvim_win_set_cursor(0, { 2, 0 })
    vim.api.nvim_input("Aexp")
    step(function()
      local cmp = require("blink.cmp")
      local first = cmp.is_menu_visible() and cmp.get_items()[1]
      return first and first.source_id == "lsp" and first.label == "exportedValue"
    end, "Blink did not rank the imported TypeScript member first", function()
      vim.api.nvim_input("<C-y>")
      step(function() return vim.api.nvim_get_current_line() == "fixture.exportedValue" end,
        "Blink did not accept the TypeScript completion", function()
          print("Blink ranked and accepted a TypeScript member (" .. server .. ")")
          vim.cmd("qa!")
        end)
    end)
  end)
elseif mode == "terraform" then
  local buffer = vim.api.nvim_get_current_buf()
  local file = vim.api.nvim_buf_get_name(buffer)
  local field_line = vim.api.nvim_buf_line_count(buffer) - 1
  local function set_field(text)
    vim.api.nvim_buf_set_lines(buffer, field_line - 1, field_line, false, { text })
  end
  local function validate(expected)
    vim.cmd("Build validate")
    assert(vim.wait(8000, function() return vim.b[buffer].ide_build_status == expected end),
      vim.inspect(vim.fn.getqflist({ title = 1, items = 1 })))
  end
  set_field("  ")
  local client
  step(function()
    client = vim.lsp.get_clients({ bufnr = buffer, name = "terraformls" })[1]
    return client and client.root_dir == vim.fs.dirname(file)
  end, "Terraform language server did not attach at the initialized module", function()
    local params = {
      position = { line = field_line - 1, character = 2 },
      textDocument = vim.lsp.util.make_text_document_params(buffer),
    }
    assert(vim.wait(12000, function()
      local reply = client:request_sync("textDocument/completion", params, 1000, buffer)
      local result = reply and reply.result
      return type(result) == "table" and vim.iter(result.items or result):any(function(item)
        return item.label == "length"
      end)
    end, 200), "Terraform language server did not load the Random provider schema")
    vim.api.nvim_win_set_cursor(0, { field_line, 0 })
    vim.api.nvim_input("Alen")
    step(function()
      local cmp = package.loaded["blink.cmp"]
      local first = cmp and cmp.is_menu_visible() and cmp.get_items()[1]
      return first and first.label == "length" and first.source_id == "lsp"
    end, "Blink did not rank the provider-defined length field first", function()
      assert(vim.api.nvim_get_current_line() == "  len")
      vim.api.nvim_input("<C-y>")
      step(function()
        return vim.api.nvim_get_current_line():find("length", 1, true)
      end, "Ctrl-y did not accept the provider field", function()
        vim.api.nvim_input("<Esc>")
        step(function() return vim.fn.mode() == "n" end, "Insert mode did not end", function()
          set_field("  length=2")
          vim.cmd.write()
          assert(vim.api.nvim_buf_get_lines(buffer, field_line - 1, field_line, false)[1] == "  length = 2",
            "Terraform did not format on save")
          validate("BUILD OK")
          set_field("  invalid_option = 2")
          vim.cmd.write()
          validate("BUILD FAILED")
          local entries = vim.fn.getqflist()
          assert(vim.iter(entries):any(function(item)
            return item.valid == 1 and item.bufnr == buffer and item.lnum == field_line and item.type == "E"
              and item.text:find("Unsupported argument", 1, true)
          end), vim.inspect(entries))
          vim.cmd.cfirst()
          assert(vim.api.nvim_buf_get_name(0) == file and vim.fn.line(".") == field_line)
          print("Terraform provider completion, format-on-save and nested quickfix validation passed")
          vim.cmd("qa!")
        end)
      end)
    end)
  end)
elseif mode == "snippet-menu" then
  vim.bo.filetype = "go"
  vim.defer_fn(function() vim.api.nvim_input("i") end, 0)
  step(function()
    return vim.api.nvim_get_mode().mode == "i" and vim.fn.maparg("<C-y>", "i") ~= ""
  end, "Blink did not load for snippet completion", function()
    vim.api.nvim_input("if")
  end)
  step(function()
    local menu = vim.iter(vim.api.nvim_list_wins()):find(function(win)
      return vim.bo[vim.api.nvim_win_get_buf(win)].filetype == "blink-cmp-menu"
    end)
    if not menu then return false end
    local lines = vim.api.nvim_buf_get_lines(vim.api.nvim_win_get_buf(menu), 0, -1, false)
    return vim.iter(lines):any(function(line) return line:find("Snippet for if statement", 1, true) end)
  end, "Blink did not show the snippet description in its menu", function()
    assert(vim.api.nvim_get_current_line() == "if", "Showing snippet descriptions changed the typed text")
    print("Blink rendered the description for the Go if snippet")
    vim.cmd("qa!")
  end)
elseif mode == "insert-path" then
  local path = vim.env.NVIM_SMOKE_ROOT .. "/completion-source/path-probe.txt"
  vim.cmd.edit(vim.fn.fnameescape(path))
  vim.defer_fn(function() vim.api.nvim_input("i") end, 0)
  step(function()
    return vim.api.nvim_get_mode().mode == "i" and vim.fn.maparg("<C-y>", "i") ~= ""
  end, "Blink did not load on InsertEnter", function()
    vim.api.nvim_input("./project_path_")
  end)
  step(function()
    local cmp = package.loaded["blink.cmp"]
    if not cmp or not cmp.is_menu_visible() then return false end
    return vim.iter(cmp.get_items()):any(function(item)
      return item.source_id == "path" and item.label == "project_path_asset.toml"
    end)
  end, "Blink did not offer a file beside the edited buffer", function()
    local cmp = require("blink.cmp")
    assert(not vim.iter(cmp.get_items()):any(function(item) return item.label == "project_path_other.toml" end))
    vim.api.nvim_input("<C-y>")
    step(function()
      return vim.api.nvim_get_current_line() == "./project_path_asset.toml"
    end, "Accepting path completion changed the relative path", function()
      print("Insert-mode path completion used the edited file's directory")
      vim.cmd("qa!")
    end)
  end)
elseif mode == "dismiss" then
  vim.cmd.file("blink_dismiss_fixture.txt")
  vim.bo.filetype = "text"
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "", "zebra_fixture" })
  vim.defer_fn(function() vim.api.nvim_input("i") end, 0)
  step(function()
    return vim.api.nvim_get_mode().mode == "i" and vim.fn.maparg("<C-e>", "i") ~= ""
  end, "Blink did not install its first-use Insert-mode mapping", function()
    vim.api.nvim_input("<C-e>")
    step(function() return vim.api.nvim_get_current_line() == "z" end, "Ctrl-e did not copy the character below", function()
      print("Ctrl-e retains its native Insert-mode action when the completion menu is closed")
      vim.cmd("qa!")
    end)
  end)
elseif mode == "picker-input" then
  local picker = Snacks.picker.files()
  step(function()
    return vim.fn.mode() == "i" and vim.bo.buftype == "prompt"
  end, "The file picker did not focus its prompt", function()
    vim.api.nvim_input("jk")
    step(function()
      return vim.fn.mode() == "i" and vim.endswith(vim.api.nvim_get_current_line(), "jk")
    end, "The Insert escape mapping swallowed a picker query", function()
      picker:close()
      step(function() return vim.fn.mode() == "n" and vim.bo.buftype == "" end,
        "The picker did not return to the editor", function()
          vim.api.nvim_input("ijk")
          step(function() return vim.fn.mode() == "n" and vim.api.nvim_get_current_line() == "" end,
            "jk stopped exiting Insert mode in a source buffer", function()
              print("jk stayed literal in the picker and exited Insert mode in the editor")
              vim.cmd("qa!")
            end)
        end)
    end)
  end)
elseif mode == "snippet-input" then
  vim.cmd.enew()
  vim.bo.filetype = "text"
  vim.cmd.startinsert()
  step(function() return vim.fn.mode() == "i" end, "Insert mode did not start", function()
    vim.snippet.expand("${1:first}\n${2:second}\n${3:third}\n${4:fourth}$0")
    local inputs = { { "J", "J" }, { "K", "K" }, { "<lt>", "<" }, { ">", ">" } }
    local function replace(index)
      step(function()
        return vim.snippet.active() and vim.fn.mode() == "s" and row() == index
      end, "The next snippet placeholder was not selected", function()
        vim.api.nvim_input(inputs[index][1])
        step(function() return vim.api.nvim_get_current_line() == inputs[index][2] end,
          "A visual editing mapping intercepted text in a snippet placeholder", function()
            if index < #inputs then
              vim.api.nvim_input("<Tab>")
              replace(index + 1)
            else
              print("Snippet placeholders accepted J, K, < and > as literal input")
              vim.cmd("qa!")
            end
          end)
      end)
    end
    replace(1)
  end)
else
  vim.cmd.startinsert()
  step(function()
    return vim.api.nvim_get_mode().mode == "i"
  end, "Insert mode did not start", function()
    vim.snippet.expand("${1:first}\n${2:second}\n$0")
    assert(vim.snippet.active() and row() == 1)
    vim.api.nvim_input("<Tab>")
    step(function() return row() == 2 end, "Tab did not reach the next placeholder", function()
      vim.api.nvim_input("<S-Tab>")
      step(function() return row() == 1 end, "Shift-Tab did not return to the first placeholder", function()
        vim.snippet.stop()
        vim.api.nvim_input("<Esc>Go(")
        step(function()
          return vim.api.nvim_get_current_line() == "()"
        end, "Opening parenthesis did not pair after leaving the snippet", function()
          print("Tab and Shift-Tab moved between snippet placeholders and autopairs still worked")
          vim.cmd("qa!")
        end)
      end)
    end)
  end)
end

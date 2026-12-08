-- ─── DAP — Debug Adapter Protocol ─────────────────────────────
local plain_icons = vim.env.NVIM_PLAIN_ICONS == "1"

return {
  {
    "mfussenegger/nvim-dap",
    cmd = { "DapContinue", "DapToggleBreakpoint", "DapClearBreakpoints", "DapToggleRepl", "DapShowLog", "DapLogPoint" },
    dependencies = {
      {
        "igorlfs/nvim-dap-view",
        main = "dap-view",
        version = "1.3.0",
        keys = {
          { "<leader>du", "<cmd>DapViewToggle<cr>", desc = "DAP: toggle UI" },
          { "<leader>de", function() require("dap-view").add_expr() end, desc = "DAP: eval/watch", mode = { "n", "x" } },
        },
        cmd = { "DapViewOpen", "DapViewClose", "DapViewToggle", "DapViewWatch", "DapViewJump" },
        opts = {
          winbar = {
            show = true,
            sections = { "scopes", "watches", "breakpoints", "threads", "exceptions", "repl", "console" },
            default_section = "scopes",
            controls = {
              enabled = true,
              position = "right",
            },
          },
          windows = { size = 0.28, position = "below" },
          auto_toggle = true,
          follow_tab = true,
        },
      },
      {
        "theHamsta/nvim-dap-virtual-text",
        opts = {
          enabled = true,
          enabled_commands = true,
          highlight_changed_variables = true,
          highlight_new_as_changed = false,
          show_stop_reason = true,
          commented = false,
          only_first_definition = true,
          all_references = false,
          clear_on_continue = false,
          display_callback = function(variable, _, _, _, options)
            if options.virt_text_pos == "inline" then
              return " = " .. variable.value
            end
            return variable.name .. " = " .. variable.value
          end,
          virt_text_pos = "eol",
          all_frames = false,
          virt_lines = false,
        },
      },
      {
        "mfussenegger/nvim-dap-python",
        config = function()
          require("core.toolchain").ensure_mason_path()
          local python = require("languages.python")
          local dap_python = require("dap-python")
          dap_python.setup("debugpy-adapter")
          local dap = require("dap")
          local default_adapter = dap.adapters.python
          dap.adapters.python = function(callback, config)
            require("core.toolchain").ensure_mason_path()
            local file = vim.api.nvim_buf_get_name(0)
            local project_file = file
            local cwd = type(config.cwd) == "string" and config.cwd ~= "" and vim.fn.fnamemodify(config.cwd, ":p")
            if type(config.program) == "string" and config.program ~= "" then
              if vim.fn.isabsolutepath(config.program) == 1 then
                project_file = config.program
              elseif cwd then
                project_file = vim.fs.joinpath(cwd, config.program)
              end
            elseif type(config.module) == "string" and config.module ~= "" and cwd then
              project_file = vim.fs.normalize(cwd)
            end
            local root = python.root(project_file)
            local py
            if config.request == "launch" then
              py = python.interpreter(root)
              if config.envFile == nil then config.envFile = vim.fs.joinpath(root, ".env") end
              if not config.pythonPath and not config.python then config.pythonPath = py end
            end
            if config.request == "attach" or vim.fn.executable("debugpy-adapter") == 1 then
              if config.request == "attach" or require("core.debug").check_adapter("debugpy-adapter") then
                default_adapter(callback, config)
              end
              return
            end
            -- Fall back to project interpreter `-m debugpy.adapter` only if debugpy is importable,
            -- or to `uv run --with debugpy` when uv is available (target script still uses .venv pythonPath).
            local function launch_with(command, args)
              default_adapter(function(adapter)
                adapter.command, adapter.args = command, args
                callback(adapter)
              end, config)
            end
            if py and python.has_debugpy(py) then
              launch_with(py, { "-m", "debugpy.adapter" })
              return
            end
            if vim.fn.executable("uv") == 1 then
              launch_with("uv", { "run", "--no-sync", "--with", "debugpy", "python", "-m", "debugpy.adapter" })
              return
            end
            require("core.debug").check_adapter("debugpy-adapter")
          end
          dap.adapters.debugpy = dap.adapters.python
          dap_python.resolve_python = function()
            local file = vim.api.nvim_buf_get_name(0)
            return python.interpreter(python.root(file ~= "" and file or vim.fn.getcwd()))
          end
        end,
      },
    },
    keys = {
      { "<F5>", function() require("dap").continue() end, desc = "Debug: start or continue" },
      { "<F9>", function() require("dap").toggle_breakpoint() end, desc = "Debug: toggle breakpoint" },
      { "<F10>", function() require("dap").step_over() end, desc = "Debug: step over" },
      { "<F11>", function() require("dap").step_into() end, desc = "Debug: step into" },
      { "<S-F11>", function() require("dap").step_out() end, desc = "Debug: step out" },
      { "<leader>db", function() require("dap").toggle_breakpoint() end, desc = "DAP: toggle breakpoint" },
      { "<leader>dx", function() require("dap").clear_breakpoints() end, desc = "DAP: clear breakpoints" },
      { "<leader>dL", "<cmd>DapLogPoint<cr>", desc = "DAP: logpoint" },
      {
        "<leader>dB",
        function()
          vim.ui.input({ prompt = "Breakpoint condition: " }, function(cond)
            if cond and cond ~= "" then
              require("dap").set_breakpoint(cond)
            end
          end)
        end,
        desc = "DAP: conditional breakpoint",
      },
      { "<leader>dc", function() require("dap").continue() end, desc = "DAP: continue" },
      { "<leader>dC", function() require("dap").run_to_cursor() end, desc = "DAP: run to cursor" },
      { "<leader>di", function() require("dap").step_into() end, desc = "DAP: step into" },
      { "<leader>do", function() require("dap").step_over() end, desc = "DAP: step over" },
      { "<leader>dO", function() require("dap").step_out() end, desc = "DAP: step out" },
      { "<leader>dp", function() require("dap").pause() end, desc = "DAP: pause" },
      { "<leader>dr", function() require("dap").restart() end, desc = "DAP: restart" },
      { "<leader>dl", function() require("dap").run_last() end, desc = "DAP: run last" },
      { "<leader>dt", function() require("dap").terminate() end, desc = "DAP: terminate" },
      { "<leader>dR", "<cmd>DapToggleRepl<cr>", desc = "DAP: toggle REPL" },
      { "<leader>dw", function() require("dap.ui.widgets").hover() end, desc = "DAP: hover inspect" },
    },
    config = function()
      local dap = require("dap")
      local project = require("core.project")
      local debug_adapter = require("core.debug")
      require("core.toolchain").ensure_mason_path()

      vim.api.nvim_create_user_command("DapLogPoint", function()
        vim.ui.input({ prompt = "Logpoint message: " }, function(message)
          if message and message ~= "" then
            dap.set_breakpoint(nil, nil, message)
          end
        end)
      end, { desc = "Set a logpoint at the cursor" })

      local sessions = {}
      local function update_status(session, active)
        sessions[session] = active or nil
        vim.g.ide_debug_active = next(sessions) ~= nil
        local lualine = package.loaded.lualine
        if lualine then
          lualine.refresh({ place = { "statusline" } })
        end
      end
      dap.listeners.after.event_initialized.ide_status = function(session) update_status(session, true) end
      dap.listeners.after.disconnect.ide_status = function(session) update_status(session, false) end
      dap.listeners.after.event_terminated.ide_status = function(session) update_status(session, false) end
      dap.listeners.after.event_exited.ide_status = function(session) update_status(session, false) end

      local function ui_input_sync(prompt, default, completion)
        local co = coroutine.running()
        if co and #vim.api.nvim_list_uis() > 0 then
          vim.ui.input({ prompt = prompt, default = default or "", completion = completion }, function(input)
            vim.schedule(function()
              coroutine.resume(co, input)
            end)
          end)
          return coroutine.yield()
        end
        return vim.fn.input(prompt, default or "", completion)
      end

      local function arguments()
        local raw = ui_input_sync("Arguments: ")
        if raw == nil then
          return dap.ABORT
        elseif raw == "" then
          return {}
        end
        return require("dap.utils").splitstr(raw)
      end

      -- Breakpoint & execution signs
      vim.fn.sign_define("DapBreakpoint", { text = plain_icons and "B" or "●", texthl = "DiagnosticError", linehl = "", numhl = "" })
      vim.fn.sign_define("DapBreakpointCondition", { text = plain_icons and "?" or "◆", texthl = "DiagnosticWarn", linehl = "", numhl = "" })
      vim.fn.sign_define("DapBreakpointRejected", { text = plain_icons and "x" or "×", texthl = "DiagnosticError", linehl = "", numhl = "" })
      vim.fn.sign_define("DapLogPoint", { text = plain_icons and "L" or "◆ ", texthl = "DiagnosticInfo", linehl = "", numhl = "" })
      vim.fn.sign_define("DapStopped", { text = plain_icons and ">" or "▶ ", texthl = "DiagnosticOk", linehl = "DapStoppedLine", numhl = "" })
      vim.api.nvim_set_hl(0, "DapStoppedLine", { default = true, link = "Visual" })

      -- CodeLLDB discovery & native GDB DAP adapter
      local mason_path = vim.fn.stdpath("data") .. "/mason/packages/codelldb"
      local codelldb_mason = mason_path .. "/extension/adapter/codelldb"
      local codelldb_cmd = nil
      if vim.fn.executable("codelldb") == 1 then
        codelldb_cmd = vim.fn.exepath("codelldb")
      elseif vim.fn.executable(codelldb_mason) == 1 then
        codelldb_cmd = codelldb_mason
      end

      dap.adapters.gdb = debug_adapter.executable("gdb", { "-q", "--interpreter=dap" })
      if codelldb_cmd then
        dap.adapters.codelldb = debug_adapter.server(codelldb_cmd, { "--port", "${port}" })
      elseif debug_adapter.has_gdb_dap() then
        dap.adapters.codelldb = dap.adapters.gdb
      else
        dap.adapters.codelldb = debug_adapter.server("codelldb", { "--port", "${port}" })
      end
      dap.adapters.lldb = dap.adapters.codelldb

      -- Shared binary discovery
      local function project_path_input(prompt, root)
        local input = ui_input_sync(prompt, root .. "/", "file")
        if not input or input == "" then return end
        local path = vim.fs.normalize(input)
        return vim.fn.isabsolutepath(path) == 1 and path or vim.fs.joinpath(root, path)
      end

      local function get_binary()
        local cwd = project.root()
        local candidates = project.find_executables(cwd)

        if #candidates == 1 then
          return candidates[1]
        end

        local co = coroutine.running()
        if co and #candidates > 0 then
          local items = vim.list_extend({}, candidates)
          items[#items + 1] = "Manually enter path..."

          vim.ui.select(items, {
            prompt = "Select executable: ",
            format_item = function(item)
              if item == "Manually enter path..." then
                return item
              end
              return vim.fs.relpath(cwd, item) or vim.fn.fnamemodify(item, ":.")
            end,
          }, function(choice)
            vim.schedule(function() coroutine.resume(co, choice) end)
          end)
          local choice = coroutine.yield()
          if not choice then return dap.ABORT end
          if choice ~= "Manually enter path..." then return choice end
        end

        local path = project_path_input("Path to executable: ", cwd)
        if not path then return dap.ABORT end
        if vim.fn.executable(path) == 0 or vim.fn.isdirectory(path) == 1 then
          vim.notify("Cannot run executable: " .. path, vim.log.levels.ERROR)
          return dap.ABORT
        end
        return path
      end

      local function native_configs()
        local primary = codelldb_cmd and "codelldb" or (debug_adapter.has_gdb_dap() and "gdb" or "codelldb")
        local configs = {
          {
            name = "Launch Binary (Smart Picker)",
            type = primary,
            request = "launch",
            program = get_binary,
            cwd = project.root,
            stopOnEntry = false,
            args = {},
          },
          {
            name = "Launch Binary with Arguments",
            type = primary,
            request = "launch",
            program = get_binary,
            cwd = project.root,
            stopOnEntry = false,
            args = arguments,
          },
          {
            name = "Attach to Process",
            type = primary,
            request = "attach",
            pid = function()
              return require("dap.utils").pick_process()
            end,
            cwd = project.root,
          },
        }
        if codelldb_cmd then
          configs[#configs + 1] = {
            name = "Load Core Dump",
            type = "codelldb",
            request = "attach",
            targetCreateCommands = function()
              local path = project_path_input("Path to core dump: ", project.root())
              if not path then return dap.ABORT end
              if vim.fn.filereadable(path) == 0 then
                vim.notify("Cannot read core dump: " .. path, vim.log.levels.ERROR)
                return dap.ABORT
              end
              return { ("target create -c %q"):format(path) }
            end,
            processCreateCommands = {},
            cwd = project.root,
          }
          if debug_adapter.has_gdb_dap() then
            configs[#configs + 1] = {
              name = "Launch Binary (GDB)",
              type = "gdb",
              request = "launch",
              program = get_binary,
              cwd = project.root,
              stopAtBeginningOfMainSubprogram = false,
              args = {},
            }
          end
        end
        return configs
      end

      dap.configurations.cpp = native_configs()
      dap.configurations.c = native_configs()
      dap.configurations.zig = native_configs()
      dap.configurations.rust = native_configs()

      -- Delve (Go)
      local dlv_path = "dlv"
      local mason_dlv = vim.fn.stdpath("data") .. "/mason/packages/delve/dlv"
      if vim.fn.executable("dlv") == 1 then
        dlv_path = vim.fn.exepath("dlv")
      elseif vim.fn.executable(mason_dlv) == 1 then
        dlv_path = mason_dlv
      end

      dap.adapters.delve = debug_adapter.server(dlv_path, { "dap", "-l", "127.0.0.1:${port}" }, function(config, done)
        if config.request == "launch" and config.mode ~= "exec" and config.buildFlags == nil then
          local path = config.program or config.cwd or vim.fn.getcwd()
          if vim.fn.isabsolutepath(path) == 0 then
            path = vim.fs.joinpath(config.cwd or vim.fn.getcwd(), path)
          end
          config.buildFlags = require("languages.go").build_flag(path)
        end
        done(config)
      end)
      dap.adapters.go = dap.adapters.delve

      dap.configurations.go = {
        {
          type = "delve",
          cwd = project.root,
          name = "Debug Package",
          request = "launch",
          program = "${fileDirname}",
        },
        {
          type = "delve",
          cwd = project.root,
          name = "Debug Current File",
          request = "launch",
          program = "${file}",
        },
        {
          type = "delve",
          cwd = project.root,
          name = "Debug Package with Arguments",
          request = "launch",
          program = "${fileDirname}",
          args = arguments,
        },
        {
          type = "delve",
          cwd = project.root,
          name = "Debug Test",
          request = "launch",
          mode = "test",
          program = "${file}",
        },
        {
          type = "delve",
          cwd = project.root,
          name = "Debug Test (Package)",
          request = "launch",
          mode = "test",
          program = "${fileDirname}",
        },
        {
          type = "delve",
          cwd = project.root,
          name = "Attach to Process",
          request = "attach",
          mode = "local",
          processId = function()
            return require("dap.utils").pick_process()
          end,
        },
      }

      -- Support project-root .vscode/launch.json even when cwd is a subdirectory
      local vscode = require("dap.ext.vscode")
      vscode.type_to_filetypes = {
        debugpy = { "python" },
        python = { "python" },
        delve = { "go" },
        go = { "go" },
        codelldb = { "c", "cpp", "rust", "zig" },
        lldb = { "c", "cpp", "rust", "zig" },
        gdb = { "c", "cpp", "rust", "zig" },
      }
      local function expand_workspace(config, root, basename)
        for key, value in pairs(config) do
          if type(value) == "table" then
            expand_workspace(value, root, basename)
          elseif type(value) == "string" then
            config[key] = value:gsub("%${workspaceFolder}", function() return root end)
              :gsub("%${workspaceFolderBasename}", function() return basename end)
          end
        end
      end
      dap.providers.configs["ide.project_launch_json"] = function(bufnr)
        local root = vim.api.nvim_buf_call(bufnr, project.root)
        local cwd = vim.fs.normalize(vim.fn.getcwd())
        if not root or vim.fs.normalize(root) == cwd then
          return {}
        end
        local path = vim.fs.joinpath(root, ".vscode/launch.json")
        if vim.fn.filereadable(path) == 0 then
          return {}
        end
        local ft = vim.bo[bufnr].filetype
        local matched = {}
        local ok, configs = pcall(vscode.getconfigs, path)
        if not ok then
          vim.notify_once(path .. "\n" .. tostring(configs), vim.log.levels.WARN, { title = "DAP" })
          return matched
        end
        for _, cfg in ipairs(configs) do
          local fts = vscode.type_to_filetypes[cfg.type] or { cfg.type }
          if vim.tbl_contains(fts, ft) then
            expand_workspace(cfg, root, vim.fs.basename(root))
            matched[#matched + 1] = cfg
          end
        end
        return matched
      end
    end,
  },
}

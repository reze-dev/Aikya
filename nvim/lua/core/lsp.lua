local M = {}

local cached_capabilities = nil
local progress_by_client = {}
local progress_by_buffer = {}
local progress_sequence = 0
local refresh_scheduled = false

local function refresh_statusline()
  if refresh_scheduled or not package.loaded.lualine then
    return
  end
  refresh_scheduled = true
  vim.defer_fn(function()
    refresh_scheduled = false
    if package.loaded.lualine then
      require("lualine").refresh({ place = { "statusline" } })
    end
  end, 80)
end

function M.capabilities()
  if cached_capabilities then
    return vim.deepcopy(cached_capabilities)
  end
  local capabilities = vim.lsp.protocol.make_client_capabilities()
  -- Advertise the edits Blink supports without initializing its editor UI during LSP setup.
  local completion = capabilities.textDocument.completion
  local item = completion.completionItem
  item.commitCharactersSupport = false
  item.preselectSupport = false
  item.resolveSupport.properties = { "documentation", "detail", "additionalTextEdits", "command", "data" }
  item.insertTextModeSupport = { valueSet = { 1 } } -- InsertTextMode.AsIs
  completion.insertTextMode = 1
  -- Oil dispatches file-operation requests for servers with matching filters.
  capabilities.workspace = capabilities.workspace or {}
  capabilities.workspace.fileOperations = {
    willCreate = true,
    didCreate = true,
    willRename = true,
    didRename = true,
    willDelete = true,
    didDelete = true,
    dynamicRegistration = false,
  }
  cached_capabilities = capabilities
  return vim.deepcopy(cached_capabilities)
end

function M.progress_text(bufnr)
  if not next(progress_by_client) then return end
  bufnr = bufnr and bufnr ~= 0 and bufnr or vim.api.nvim_get_current_buf()
  local cached = progress_by_buffer[bufnr]
  if cached ~= nil then return cached or nil end
  local latest
  for _, client in ipairs(vim.lsp.get_clients({ bufnr = bufnr })) do
    local pending = progress_by_client[client.id]
    if pending then
      for _, progress in pairs(pending) do
        if not latest or progress.sequence > latest.sequence then
          latest = progress
        end
      end
    end
  end
  progress_by_buffer[bufnr] = latest and latest.text or false
  return latest and latest.text
end

function M.restart_clangd(root)
  if not package.loaded["vim.lsp"] then return end
  for _, client in ipairs(vim.lsp.get_clients({ name = "clangd" })) do
    if not client:is_stopped() and type(client._restart) == "function" then
      for buf in pairs(client.attached_buffers) do
        local file = vim.api.nvim_buf_is_loaded(buf) and vim.api.nvim_buf_get_name(buf)
        if file and file ~= "" and vim.fs.relpath(root, file) then
          -- Neovim's restart keeps every attachment. The named Ex command matches all projects.
          client:_restart()
          break
        end
      end
    end
  end
end

function M.setup()
  local lsp = vim.lsp
  local severity = vim.diagnostic.severity
  local plain = vim.env.NVIM_PLAIN_ICONS == "1"
  vim.diagnostic.config({
    underline = true,
    update_in_insert = false,
    virtual_text = { spacing = 2, source = "if_many", prefix = "●" },
    severity_sort = true,
    float = { style = "minimal", border = "rounded", source = true, header = "", prefix = "" },
    signs = {
      text = {
        [severity.ERROR] = plain and "E" or "",
        [severity.WARN] = plain and "W" or "",
        [severity.HINT] = plain and "H" or "󰌵",
        [severity.INFO] = plain and "I" or "",
      },
    },
  })

  local function toggle_inlay()
    local filter = { bufnr = vim.api.nvim_get_current_buf() }
    lsp.inlay_hint.enable(not lsp.inlay_hint.is_enabled(filter), filter)
  end
  local function has_workspace(client)
    return client.workspace_folders ~= nil
  end
  local actions = {
    { "gd", "textDocument/definition", lsp.buf.definition, "Go to definition" },
    { "gD", "textDocument/declaration", lsp.buf.declaration, "Go to declaration" },
    { "grr", "textDocument/references", lsp.buf.references, "Find references" },
    { "gri", "textDocument/implementation", lsp.buf.implementation, "Go to implementation" },
    { "<leader>D", "textDocument/typeDefinition", lsp.buf.type_definition, "Go to type definition" },
    { "<leader>li", "textDocument/prepareCallHierarchy", lsp.buf.incoming_calls, "Incoming calls" },
    { "<leader>lo", "textDocument/prepareCallHierarchy", lsp.buf.outgoing_calls, "Outgoing calls" },
    { "<leader>lt", "textDocument/prepareTypeHierarchy", function() lsp.buf.typehierarchy("subtypes") end, "Subtypes" },
    { "<leader>lT", "textDocument/prepareTypeHierarchy", function() lsp.buf.typehierarchy("supertypes") end, "Supertypes" },
    { "K", "textDocument/hover", lsp.buf.hover, "Hover documentation" },
    { "<leader>lk", "textDocument/signatureHelp", lsp.buf.signature_help, "Signature help" },
    { "<leader>ca", "textDocument/codeAction", lsp.buf.code_action, "Code action", { "n", "x" } },
    { "<leader>cr", "textDocument/rename", lsp.buf.rename, "Rename symbol" },
    { "<leader>rn", "textDocument/rename", lsp.buf.rename, "Rename symbol" },
    { "<F2>", "textDocument/rename", lsp.buf.rename, "Rename symbol" },
    { "<leader>ll", "textDocument/codeLens", lsp.codelens.run, "Run codelens" },
    { "<leader>lwa", has_workspace, lsp.buf.add_workspace_folder, "Add workspace folder" },
    { "<leader>lwr", has_workspace, lsp.buf.remove_workspace_folder, "Remove workspace folder" },
    { "<leader>lwl", has_workspace, function() vim.print(lsp.buf.list_workspace_folders()) end, "List workspace folders" },
    { "<leader>lh", "textDocument/inlayHint", toggle_inlay, "Toggle inlay hints" },
    { "<leader>ui", "textDocument/inlayHint", toggle_inlay, "Toggle inlay hints" },
  }
  local function supports(client, capability, buf)
    if type(capability) == "function" then
      return capability(client)
    end
    return client:supports_method(capability, buf)
  end
  local function has_provider(clients, capability, buf, excluding)
    for _, client in ipairs(clients) do
      if client.id ~= excluding and supports(client, capability, buf) then
        return true
      end
    end
    return false
  end

  local attach = vim.api.nvim_create_augroup("UserLspConfig", { clear = true })
  local highlight = vim.api.nvim_create_augroup("LspDocumentHighlight", { clear = true })
  local folding = vim.api.nvim_create_augroup("LspFoldingFallback", { clear = true })
  local folding_method = "textDocument/foldingRange"
  local function apply_folding(buf, win)
    if vim.b[buf].bigfile or vim.treesitter.highlighter.active[buf] then return end
    local options = vim.wo[win][0]
    if options.foldmethod == "manual" and options.foldexpr == "0"
        or options.foldmethod == "expr" and options.foldexpr == vim.treesitter.foldexpr then
      options.foldmethod = "expr"
      options.foldexpr = lsp.foldexpr
    end
  end
  vim.api.nvim_create_autocmd("LspAttach", {
    group = attach,
    callback = function(ev)
      local client = lsp.get_client_by_id(ev.data.client_id)
      if not client then return end
      local buf = ev.buf
      progress_by_buffer[buf] = nil
      local clients = lsp.get_clients({ bufnr = buf })
      for _, action in ipairs(actions) do
        local lhs, capability, fn, desc, modes = unpack(action)
        if supports(client, capability, buf) and not has_provider(clients, capability, buf, client.id) then
          vim.keymap.set(modes or "n", lhs, function()
            if has_provider(lsp.get_clients({ bufnr = buf }), capability, buf) then
              fn()
            else
              vim.notify("No attached server supports " .. desc:lower(), vim.log.levels.INFO)
            end
          end, { buf = buf, desc = "LSP: " .. desc })
        end
      end

      if client:supports_method("textDocument/inlayHint", buf)
          and not has_provider(clients, "textDocument/inlayHint", buf, client.id) then
        lsp.inlay_hint.enable(true, { bufnr = buf })
      end

      -- Use LSP folding as a fallback when no Tree-sitter parser is active for the buffer.
      if client:supports_method(folding_method, buf) and not has_provider(clients, folding_method, buf, client.id) then
        vim.api.nvim_create_autocmd("BufWinEnter", {
          group = folding,
          buf = buf,
          callback = function()
            local win = vim.api.nvim_get_current_win()
            if vim.api.nvim_win_get_buf(win) == buf then apply_folding(buf, win) end
          end,
        })
        for _, win in ipairs(vim.fn.win_findbuf(buf)) do
          apply_folding(buf, win)
        end
      end

      if client:supports_method("textDocument/documentHighlight", buf) then
        vim.api.nvim_clear_autocmds({ group = highlight, buf = buf })
        vim.api.nvim_create_autocmd("CursorHold", {
          group = highlight,
          buf = buf,
          callback = lsp.buf.document_highlight,
        })
        vim.api.nvim_create_autocmd({ "CursorMoved", "InsertEnter", "BufLeave" }, {
          group = highlight,
          buf = buf,
          callback = lsp.buf.clear_references,
        })
      end
    end,
  })

  vim.api.nvim_create_autocmd("LspDetach", {
    group = attach,
    callback = function(ev)
      local buf, id = ev.buf, ev.data.client_id
      if progress_by_client[id] then
        -- LspDetach runs before Neovim removes the buffer from the client.
        vim.schedule(function()
          progress_by_buffer[buf] = nil
          local client = lsp.get_client_by_id(id)
          if not client or not next(client.attached_buffers) then
            progress_by_client[id] = nil
          end
          refresh_statusline()
        end)
      end
      local clients = lsp.get_clients({ bufnr = buf })
      if not has_provider(clients, folding_method, buf, id) then
        vim.api.nvim_clear_autocmds({ group = folding, buf = buf })
        for _, win in ipairs(vim.fn.win_findbuf(buf)) do
          local options = vim.wo[win][0]
          if options.foldexpr == lsp.foldexpr then
            if options.foldmethod == "expr" then options.foldmethod = "manual" end
            options.foldexpr = "0"
          end
        end
      end
      vim.api.nvim_buf_call(buf, function()
        for _, action in ipairs(actions) do
          local lhs, capability, _, desc, modes = unpack(action)
          if not has_provider(clients, capability, buf, id) then
            for _, mode in ipairs(modes or { "n" }) do
              local map = vim.fn.maparg(lhs, mode, false, true)
              if map.buffer == 1 and map.desc == "LSP: " .. desc then
                vim.keymap.del(mode, lhs, { buf = buf })
              end
            end
          end
        end
        if not has_provider(clients, "textDocument/documentHighlight", buf, id) then
          vim.api.nvim_clear_autocmds({ group = highlight, buf = buf })
          lsp.buf.clear_references()
        end
      end)
    end,
  })

  vim.api.nvim_create_autocmd("BufWipeout", {
    group = attach,
    callback = function(ev) progress_by_buffer[ev.buf] = nil end,
  })

  vim.api.nvim_create_autocmd("LspProgress", {
    group = attach,
    callback = function(ev)
      local params = ev.data and ev.data.params
      local value = params and params.value
      local id = ev.data and ev.data.client_id
      if not id or type(value) ~= "table" or params.token == nil then return end
      local client = lsp.get_client_by_id(id)
      if not client then return end
      for buf in pairs(client.attached_buffers) do
        progress_by_buffer[buf] = nil
      end
      local pending = progress_by_client[id] or {}
      if value.kind == "end" then
        pending[params.token] = nil
        progress_by_client[id] = next(pending) and pending or nil
      else
        local title = value.title or "indexing"
        progress_sequence = progress_sequence + 1
        pending[params.token] = {
          text = value.percentage and string.format("%s %d%%", title, value.percentage) or title,
          sequence = progress_sequence,
        }
        progress_by_client[id] = pending
      end
      refresh_statusline()
    end,
  })

  vim.keymap.set("n", "<leader>ld", vim.diagnostic.open_float, { desc = "Line diagnostics" })
  vim.keymap.set("n", "<leader>cd", vim.diagnostic.open_float, { desc = "Line diagnostics" })
  local function preview_diagnostic(diagnostic, bufnr)
    if diagnostic and vim.api.nvim_get_current_buf() == bufnr and vim.fn.line(".") == diagnostic.lnum + 1 then
      vim.diagnostic.open_float({ bufnr = bufnr, scope = "cursor", focus = false })
    end
  end
  for key, offset in pairs({ ["["] = -1, ["]"] = 1 }) do
    vim.keymap.set("n", key .. "d", function()
      vim.diagnostic.jump({ count = offset * vim.v.count1, on_jump = preview_diagnostic })
    end, { desc = offset == -1 and "Previous diagnostic" or "Next diagnostic" })
    vim.keymap.set("n", key .. "e", function()
      vim.diagnostic.jump({ count = offset * vim.v.count1, on_jump = preview_diagnostic, severity = severity.ERROR })
    end, { desc = offset == -1 and "Previous error" or "Next error" })
  end
end

local wrapped_servers = {}

function M.enable(servers)
  local lsp = vim.lsp
  local toolchain = require("core.toolchain")
  for _, name in ipairs(servers) do
    if not wrapped_servers[name] then
      wrapped_servers[name] = true
      local config = lsp.config[name]
      local root = config and config.root_dir
      local markers = config and config.root_markers
      local command = config and config.cmd
      local node_command = toolchain.NODE_LANGUAGE_SERVERS[name]
      if node_command and type(command) == "table" and command[1] ~= node_command[1] then
        node_command = nil
      end
      local binary = type(command) == "table" and command[1]
      local overrides = {
        root_dir = function(buf, ready)
          if vim.b[buf].bigfile or vim.bo[buf].buftype ~= "" then
            return
          end
          local function ready_if_available(directory)
            if node_command then
              if toolchain.node_executable(directory, node_command[1]) then ready(directory) end
            elseif not binary or vim.fn.executable(binary) == 1 then
              ready(directory)
            end
          end
          if type(root) == "function" then
            root(buf, ready_if_available)
          else
            ready_if_available(root or (markers and vim.fs.root(buf, markers)))
          end
        end,
      }
      if node_command then
        overrides.cmd = function(dispatchers, client_config)
          local executable = toolchain.node_executable(client_config.root_dir, node_command[1])
          if not executable then return end
          local args = vim.deepcopy(type(command) == "table" and command or node_command)
          args[1] = executable
          return lsp.rpc.start(args, dispatchers, {
            cwd = client_config.cmd_cwd or client_config.root_dir,
            env = client_config.cmd_env,
            detached = client_config.detached,
          })
        end
      end
      lsp.config(name, overrides)
    end
  end
  lsp.enable(servers)
end

return M

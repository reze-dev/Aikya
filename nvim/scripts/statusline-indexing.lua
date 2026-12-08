vim.defer_fn(function()
  local ok, err = xpcall(function()
    local sample = dofile(vim.env.NVIM_SMOKE_CONFIG .. "/scripts/statusline-sample.lua")
    local indexed = false
    vim.api.nvim_create_autocmd("LspProgress", {
      callback = function(event)
        local progress = event.data.params.value
        local client = vim.lsp.get_client_by_id(event.data.client_id)
        if client and client.name == "rust-analyzer" and type(progress) == "table"
          and progress.kind ~= "end" and progress.title == "Roots Scanned"
          and vim.o.statusline:find("lualine", 1, true) then
          sample("rust-analyzer workspace indexing")
          indexed = true
          return true
        end
      end,
    })
    vim.cmd.edit("src/main.rs")
    require("lualine").refresh({ force = true, place = { "statusline" } })
    assert(vim.wait(12000, function() return indexed end), "No rust-analyzer indexing event with an active statusline")

    local buf = vim.api.nvim_get_current_buf()
    local client = assert(vim.lsp.get_clients({ bufnr = buf, name = "rust-analyzer" })[1])
    local progress = require("core.lsp").progress_text
    vim.o.columns = 160
    local function statusline()
      require("lualine").refresh({ force = true, place = { "statusline" } })
      return vim.api.nvim_eval_statusline(vim.o.statusline, { maxwidth = 160 }).str
    end
    local function emit(token, value)
      vim.api.nvim_exec_autocmds("LspProgress", {
        pattern = value.kind,
        data = { client_id = client.id, params = { token = token, value = value } },
      })
    end
    emit("smoke-project", { kind = "begin", title = "Project indexing", percentage = 40 })
    emit("smoke-dependencies", { kind = "begin", title = "Dependency indexing" })
    assert(statusline():find("Dependency indexing", 1, true), "Latest active task was not displayed")
    local get_clients = vim.lsp.get_clients
    vim.lsp.get_clients = function() error("Progress lookup examined clients after rendering the same state") end
    local cached, text = pcall(progress, buf)
    vim.lsp.get_clients = get_clients
    assert(cached and text == "Dependency indexing", tostring(text))
    emit("smoke-dependencies", { kind = "end" })
    assert(statusline():find("Project indexing 40%", 1, true), "Ending one task hid a different active task")
    emit("smoke-project", { kind = "end" })
    assert(progress(buf) ~= "Project indexing 40%", "Completed task remained visible")

    emit("smoke-detach", { kind = "begin", title = "Detached task" })
    vim.lsp.buf_detach_client(buf, client.id)
    local detached = false
    vim.schedule(function() detached = true end)
    assert(vim.wait(1000, function() return detached end), "Detach callbacks did not run")
    assert(vim.lsp.buf_attach_client(buf, client.id))
    assert(progress(buf) ~= "Detached task", "Detached client retained stale indexing state")
    print("Concurrent LSP tasks and detach cleanup passed")
  end, debug.traceback)
  if not ok then
    io.stderr:write(err .. "\n")
    vim.cmd("cquit 1")
  end
  vim.cmd("qa!")
end, 120)

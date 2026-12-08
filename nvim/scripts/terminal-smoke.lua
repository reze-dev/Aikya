local function later(check)
  vim.defer_fn(function()
    local ok, err = xpcall(check, debug.traceback)
    if not ok then
      io.stderr:write(err .. "\n")
      vim.cmd("cquit 1")
    end
  end, 30)
end

later(function()
  local source = vim.api.nvim_get_current_buf()
  local numbers = vim.wo.number
  local relative_numbers = vim.wo.relativenumber
  local output = vim.api.nvim_create_buf(false, true)
  vim.api.nvim_open_term(output, {})
  local hidden_job = vim.api.nvim_create_buf(false, true)
  vim.api.nvim_buf_call(hidden_job, function()
    assert(vim.fn.jobstart({ "sh", "-c", "printf hidden" }, { term = true }) > 0)
  end)

  later(function()
    assert(vim.api.nvim_get_current_buf() == source and vim.fn.mode() == "n",
      "Background terminal output changed the source buffer or mode")
    assert(vim.wo.number == numbers and vim.wo.relativenumber == relative_numbers,
      "Background terminal output changed the source window options")
    Snacks.terminal.open({ "sh", "-c", "printf run-output" }, { interactive = false })

    later(function()
      assert(vim.bo.buftype == "terminal" and vim.fn.mode() == "n",
        "A non-interactive Snacks terminal entered Terminal mode")
      vim.cmd.close()

      Snacks.terminal.open(nil, { cwd = vim.env.NVIM_SMOKE_ROOT })
      later(function()
        assert(vim.bo.buftype == "terminal" and vim.fn.mode() == "t",
          "An interactive Snacks shell did not start in Terminal mode")
        vim.api.nvim_input("<C-\\><C-n>")

        later(function()
          vim.cmd.close()
          vim.cmd("terminal sleep 5")
          later(function()
            assert(vim.bo.buftype == "terminal" and vim.fn.mode() == "t",
              "An interactive :terminal did not start in Terminal mode")
            assert(not vim.wo.number and not vim.wo.relativenumber and vim.wo.signcolumn == "no",
              "Neovim did not apply its terminal window defaults")
            print("Background output preserved Normal mode, and interactive shells entered Terminal mode")
            vim.cmd("qa!")
          end)
        end)
      end)
    end)
  end)
end)

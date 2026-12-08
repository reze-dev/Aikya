-- ─── Git Integration ──────────────────────────────────────────
return {
  {
    "lewis6991/gitsigns.nvim",
    event = { "BufReadPre", "BufNewFile" },
    opts = {
      signs = {
        add = { text = "▎" },
        change = { text = "▎" },
        delete = { text = "▁" },
        topdelete = { text = "▁" },
        changedelete = { text = "▎" },
        untracked = { text = "▎" },
      },
      signs_staged = {
        add = { text = "▎" },
        change = { text = "▎" },
        delete = { text = "▁" },
        topdelete = { text = "▁" },
        changedelete = { text = "▎" },
      },
      current_line_blame = false,
      current_line_blame_opts = {
        virt_text = true,
        virt_text_pos = "eol",
        delay = 500,
        ignore_whitespace = false,
      },
      current_line_blame_formatter = "<author>, <author_time:%R> - <summary>",
      preview_config = {
        border = "rounded",
        style = "minimal",
        relative = "cursor",
        row = 0,
        col = 1,
      },
      on_attach = function(bufnr)
        if vim.b[bufnr].bigfile then
          return false
        end
        local gs = package.loaded.gitsigns

        local function map(mode, l, r, opts)
          opts = opts or {}
          opts.buf = bufnr
          vim.keymap.set(mode, l, r, opts)
        end

        map("n", "]g", function()
          if vim.wo.diff then
            vim.cmd.normal({ "]c", bang = true })
          else
            gs.nav_hunk("next", { target = "all" })
          end
        end, { desc = "Next git hunk" })

        map("n", "[g", function()
          if vim.wo.diff then
            vim.cmd.normal({ "[c", bang = true })
          else
            gs.nav_hunk("prev", { target = "all" })
          end
        end, { desc = "Previous git hunk" })

        for lhs, flags in pairs({ ["]x"] = "W", ["[x"] = "bW" }) do
          map("n", lhs, function()
            if vim.fn.search([[^<\{7,}\%(\s\|$\)]], flags) == 0 then
              vim.notify("No further Git conflict marker", vim.log.levels.INFO)
            end
          end, { desc = lhs == "]x" and "Next Git conflict" or "Previous Git conflict" })
        end

        map("n", "<leader>gs", gs.stage_hunk, { desc = "Git: stage hunk" })
        map("n", "<leader>gr", gs.reset_hunk, { desc = "Git: reset hunk" })
        map("x", "<leader>gs", function() gs.stage_hunk({ vim.fn.line("."), vim.fn.line("v") }) end, { desc = "Git: stage hunk" })
        map("x", "<leader>gr", function() gs.reset_hunk({ vim.fn.line("."), vim.fn.line("v") }) end, { desc = "Git: reset hunk" })
        map("n", "<leader>gS", gs.stage_buffer, { desc = "Git: stage buffer" })
        map("n", "<leader>gR", gs.reset_buffer, { desc = "Git: reset buffer" })
        map("n", "<leader>gu", gs.undo_stage_hunk, { desc = "Git: undo stage hunk" })
        map("n", "<leader>gp", gs.preview_hunk, { desc = "Git: preview hunk" })
        map("n", "<leader>gb", function() gs.blame_line({ full = true }) end, { desc = "Git: blame line" })
        map("n", "<leader>gB", gs.toggle_current_line_blame, { desc = "Git: toggle line blame" })
        map("n", "<leader>gd", gs.diffthis, { desc = "Git: diff this" })
        map("n", "<leader>gD", function() gs.diffthis("~") end, { desc = "Git: diff this ~" })

        map({ "o", "x" }, "ih", ":<C-U>Gitsigns select_hunk<cr>", { desc = "Select git hunk" })
      end,
    },
  },
}

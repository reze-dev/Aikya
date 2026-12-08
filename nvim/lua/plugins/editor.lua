return {
  -- ─── Autopairs ───────────────────────────────────────────────
  {
    "windwp/nvim-autopairs",
    event = "InsertEnter",
    opts = {
      check_ts = true,
      ts_config = {
        lua = { "string", "source" },
        javascript = { "string", "template_string" },
        java = false,
      },
      disable_filetype = { "snacks_picker_input", "TelescopePrompt", "spectre_panel" },
      fast_wrap = {
        map = "<M-e>",
        chars = { "{", "[", "(", '"', "'" },
        pattern = [=[[%'%"%>%]%)%}%,]]=],
        end_key = "$",
        before_key = "h",
        after_key = "l",
        cursor_pos_before = true,
        keys = "qwertyuiopzxcvbnmasdfghjkl",
        manual_position = true,
        highlight = "Search",
        highlight_grey = "Comment",
      },
    },
  },

  -- ─── Surround ────────────────────────────────────────────────
  {
    "echasnovski/mini.surround",
    version = "*",
    event = "VeryLazy",
    opts = {
      mappings = {
        add = "ys",
        delete = "ds",
        replace = "cs",
        find = "sf",
        find_left = "sF",
        highlight = "sh",
        suffix_last = "l",
        suffix_next = "n",
      },
    },
  },

  -- ─── Text Objects ────────────────────────────────────────────
  {
    "echasnovski/mini.ai",
    version = "*",
    event = "VeryLazy",
    dependencies = { "nvim-treesitter/nvim-treesitter" },
    config = function()
      local ai = require("mini.ai")
      ai.setup({
        n_lines = 500,
        custom_textobjects = {
          o = ai.gen_spec.treesitter({
            a = { "@block.outer", "@conditional.outer", "@loop.outer" },
            i = { "@block.inner", "@conditional.inner", "@loop.inner" },
          }, {}),
          f = ai.gen_spec.treesitter({ a = "@function.outer", i = "@function.inner" }, {}),
          c = ai.gen_spec.treesitter({ a = "@class.outer", i = "@class.inner" }, {}),
          a = ai.gen_spec.treesitter({ a = "@parameter.outer", i = "@parameter.inner" }, {}),
          l = ai.gen_spec.treesitter({ a = "@loop.outer", i = "@loop.inner" }, {}),
          b = ai.gen_spec.treesitter({ a = "@block.outer", i = "@block.inner" }, {}),
        },
      })
    end,
  },

  -- ─── Motion Trainers (Opt-in) ────────────────────────────────
  {
    "m4xshen/hardtime.nvim",
    dependencies = { "MunifTanjim/nui.nvim", "nvim-lua/plenary.nvim" },
    cmd = { "Hardtime" },
    keys = {
      { "<leader>uh", function() require("hardtime").toggle() end, desc = "Toggle Hardtime (motion trainer)" },
    },
    opts = {
      enabled = false,
      max_count = 3,
      disabled_filetypes = {
        "qf", "netrw", "NvimTree", "lazy", "mason", "oil",
        "snacks_dashboard", "snacks_picker_input", "snacks_picker_list",
        "dashboard", "trouble", "harpoon", "help", "undotree",
        "dap-view", "dap-view-term", "dap-repl",
      },
      disabled_buftypes = { "nofile", "prompt", "quickfix", "terminal" },
    },
  },

  {
    "tris203/precognition.nvim",
    cmd = { "Precognition" },
    keys = {
      { "<leader>up", function() require("precognition").toggle() end, desc = "Toggle Precognition (motion guide)" },
    },
    opts = {
      start_visible = false,
      show_blank = true,
    },
  },
}

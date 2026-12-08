-- ─── Treesitter (nvim-treesitter `main` API) ────────────────────
return {
  {
    "nvim-treesitter/nvim-treesitter",
    branch = "main",
    build = ":TSUpdate",
    event = { "BufReadPre", "BufNewFile", "VeryLazy" },
    cmd = { "TSUpdate", "TSInstall", "TSUninstall", "InstallParsers" },
    dependencies = {
      "nvim-treesitter/nvim-treesitter-textobjects",
    },
    opts = {
      core_parsers = {
        "c", "cpp", "rust", "go", "gomod", "gowork", "gosum", "python",
        "lua", "luadoc", "toml", "yaml", "json", "bash", "dockerfile",
        "markdown", "markdown_inline", "diff", "query", "vim", "vimdoc", "regex",
      },
      ensure_installed = {
        -- Systems
        "c", "cpp", "rust", "go", "gomod", "gowork", "gosum", "gotmpl",
        "llvm", "make", "cmake", "zig", "python", "lua", "luadoc", "luap",
        -- Web
        "javascript", "typescript", "tsx", "html", "css", "scss",
        -- Data
        "json", "json5", "yaml", "toml", "xml",
        -- Config & Infrastructure
        "nix", "fish", "bash", "dockerfile", "hcl", "terraform",
        -- Docs
        "markdown", "markdown_inline", "vimdoc", "vim", "regex",
        -- Other
        "query", "diff", "gitcommit", "gitignore", "git_rebase", "sql", "printf",
      },
    },
    config = function(_, opts)
      local ts = require("nvim-treesitter")
      vim.treesitter.language.register("json5", "jsonc")
      vim.treesitter.language.register("yaml", { "yaml.ansible", "yaml.helm-values", "yaml.docker-compose" })
      vim.treesitter.language.register("bash", { "sh" })

      local install_dir = vim.fn.stdpath("data") .. "/treesitter"
      local core_marker = install_dir .. "/.core-bootstrapped"
      -- Neovim skips non-existent runtimepath dirs during initial expansion;
      -- ensure parser/queries directories exist before nvim-treesitter modifies rtp.
      vim.fn.mkdir(install_dir .. "/parser", "p")
      vim.fn.mkdir(install_dir .. "/queries", "p")
      ts.setup({
        install_dir = install_dir,
      })

      local pending_langs = {}
      local failed_langs = {}

      local function attach_treesitter(buf)
        if not vim.api.nvim_buf_is_valid(buf) or vim.bo[buf].buftype ~= "" or vim.b[buf].bigfile then
          return false
        end
        if pcall(vim.treesitter.start, buf) and vim.treesitter.highlighter.active[buf] then
          for _, win in ipairs(vim.fn.win_findbuf(buf)) do
            vim.wo[win][0].foldmethod = "expr"
            vim.wo[win][0].foldexpr = vim.treesitter.foldexpr
          end
          return true
        end
        return false
      end

      local function auto_install_langs(langs, on_done)
        if vim.env.NVIM_SKIP_AUTO_INSTALL == "1" then
          return
        end
        if #vim.api.nvim_list_uis() == 0 then
          if vim.v.vim_did_enter == 0 then
            vim.api.nvim_create_autocmd("UIEnter", {
              once = true,
              callback = function()
                auto_install_langs(langs, on_done)
              end,
            })
          end
          return
        end
        local available = require("nvim-treesitter.parsers")
        local queued = {}
        local need_force = false
        for _, lang in ipairs(langs) do
          if available[lang] and not pending_langs[lang] and not failed_langs[lang] then
            local has_parser = #vim.api.nvim_get_runtime_file("parser/" .. lang .. ".*", false) > 0
            if not has_parser then
              pending_langs[lang] = true
              queued[#queued + 1] = lang
              if vim.uv.fs_stat(install_dir .. "/queries/" .. lang) then
                need_force = true
              end
            end
          end
        end
        if #queued == 0 then
          if on_done then
            on_done(true)
          end
          return
        end
        local task = ts.install(queued, need_force and { force = true } or nil)
        if not task or not task.await then
          return
        end
        task:await(function(err, ok)
          vim.schedule(function()
            local success = err == nil and ok ~= false
            for _, lang in ipairs(queued) do
              pending_langs[lang] = nil
              if not success then
                failed_langs[lang] = true
              end
            end
            if not success then
              vim.notify("Tree-sitter parser install warning: " .. tostring(err), vim.log.levels.WARN)
            else
              vim.o.rtp = vim.o.rtp
              for _, buf in ipairs(vim.api.nvim_list_bufs()) do
                attach_treesitter(buf)
              end
            end
            if on_done then
              on_done(success)
            end
          end)
        end)
      end

      vim.api.nvim_create_user_command("InstallParsers", function()
        ts.install(opts.ensure_installed)
      end, { desc = "Install the configured Tree-sitter parsers" })

      vim.api.nvim_create_autocmd("User", {
        pattern = "VeryLazy",
        once = true,
        callback = function()
          if not vim.uv.fs_stat(core_marker) then
            auto_install_langs(opts.core_parsers, function(ok)
              if ok then
                vim.fn.mkdir(install_dir, "p")
                pcall(vim.fn.writefile, { tostring(os.time()) }, core_marker)
              end
            end)
          end
        end,
      })

      local group = vim.api.nvim_create_augroup("TreesitterStart", { clear = true })
      vim.api.nvim_create_autocmd("FileType", {
        group = group,
        callback = function(args)
          if vim.bo[args.buf].buftype ~= "" or vim.b[args.buf].bigfile then
            return
          end
          if not attach_treesitter(args.buf) then
            local lang = vim.treesitter.language.get_lang(args.match) or args.match
            auto_install_langs({ lang })
          end
        end,
      })

      local move = require("nvim-treesitter-textobjects.move")
      local function motion(key, jump, query, desc)
        vim.keymap.set({ "n", "x", "o" }, key, function()
          if vim.wo.diff and (key == "]c" or key == "[c") then
            vim.cmd.normal({ args = { vim.v.count1 .. key }, bang = true })
            return
          end
          jump(query, "textobjects")
        end, { desc = desc })
      end

      for key, object in pairs({ f = "function", c = "class", a = "parameter" }) do
        local query = "@" .. object .. ".outer"
        motion("]" .. key, move.goto_next_start, query, "Next " .. object)
        motion("[" .. key, move.goto_previous_start, query, "Previous " .. object)
      end
      for key, object in pairs({ F = "function", C = "class" }) do
        local query = "@" .. object .. ".outer"
        motion("]" .. key, move.goto_next_end, query, "End of next " .. object)
        motion("[" .. key, move.goto_previous_end, query, "End of previous " .. object)
      end

      local swap = require("nvim-treesitter-textobjects.swap")
      vim.keymap.set("n", "<leader>cx", function()
        swap.swap_next("@parameter.inner")
      end, { desc = "Swap with next parameter" })
      vim.keymap.set("n", "<leader>cX", function()
        swap.swap_previous("@parameter.inner")
      end, { desc = "Swap with previous parameter" })

      vim.keymap.set({ "n", "x" }, "<C-space>", function()
        vim.treesitter.select("parent", vim.v.count1)
      end, { desc = "Expand syntax selection" })
      vim.keymap.set("x", "<BS>", function()
        vim.treesitter.select("child", vim.v.count1)
      end, { desc = "Shrink syntax selection" })
    end,
  },
}

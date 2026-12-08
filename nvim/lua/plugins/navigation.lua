local plain_icons = vim.env.NVIM_PLAIN_ICONS == "1"
local dashboard = require("core.dashboard")

-- Harpoon 2 working-set keybindings
local function harpoon_add()
  if vim.bo.buftype == "" and vim.api.nvim_buf_get_name(0) ~= "" then
    require("core.harpoon").list():add()
  end
end

local function harpoon_menu()
  require("harpoon").ui:toggle_quick_menu(require("core.harpoon").list())
end

local harpoon_keys = {
  { "<leader>a", harpoon_add, desc = "Harpoon: add file" },
  { "<leader>ha", harpoon_add, desc = "Harpoon: add file" },
  { "<C-e>", harpoon_menu, desc = "Harpoon: toggle menu" },
  { "<leader>hh", harpoon_menu, desc = "Harpoon: toggle menu" },
  { "<leader>hr", function() require("core.harpoon").list():remove() end, desc = "Harpoon: remove file" },
  { "<leader>hf", function() require("core.harpoon").pick() end, desc = "Harpoon: find marked file" },
  { "[h", function() require("core.harpoon").step(-1) end, desc = "Harpoon: previous file" },
  { "]h", function() require("core.harpoon").step(1) end, desc = "Harpoon: next file" },
}
for index = 1, 9 do
  local function select() require("core.harpoon").list():select(index) end
  local desc = "Harpoon: file " .. index
  harpoon_keys[#harpoon_keys + 1] = { "<leader>h" .. index, select, desc = desc }
  if index <= 5 then
    harpoon_keys[#harpoon_keys + 1] = { "<leader>" .. index, select, desc = desc }
  end
end

-- Oil directory startup detection
local function needs_oil(path)
  return vim.startswith(path, "oil://") or vim.startswith(path, "oil-ssh://") or vim.fn.isdirectory(path) == 1
end

local directory_start = false
for _, arg in ipairs(vim.fn.argv()) do
  if needs_oil(arg) then
    directory_start = true
    break
  end
end

local function toggle_project_terminal(position, count)
  local terminal = vim.bo.buftype == "terminal" and vim.b.snacks_terminal
  local cwd = terminal and terminal.cwd or require("core.project").root()
  Snacks.terminal.toggle(nil, { cwd = cwd, count = count, win = { position = position } })
end

local function toggle_float_terminal()
  toggle_project_terminal("float", 1)
end

local function in_git_repository(action)
  return function()
    local project = require("core.project")
    local file = vim.bo.buftype == "" and vim.api.nvim_buf_get_name(0) or ""
    local root = project.git_root(file ~= "" and file or project.root())
    if not root then
      vim.notify("No Git repository for the current buffer", vim.log.levels.INFO)
      return
    end
    return action({ cwd = root })
  end
end

local function git_picker(source)
  return in_git_repository(function(opts)
    if source == "git_log" or source == "git_log_file" then
      opts.confirm = "focus_preview"
    end
    return Snacks.picker[source](opts)
  end)
end

local function find_projects(opts, ctx)
  local project = require("core.project")
  local roots = vim.deepcopy(opts.projects or {})
  if opts.recent then
    vim.list_extend(roots, project.recent_roots())
  end
  local patterns = vim.list_extend(vim.deepcopy(opts.patterns or {}), project.marker_names())
  return require("snacks.picker.source.recent").projects(vim.tbl_extend("force", opts, {
    recent = false,
    projects = roots,
    patterns = vim.list.unique(patterns),
  }), ctx)
end

local function open_project(picker, item)
  picker:close()
  if not item then return end
  local directory = Snacks.picker.util.path(item)
  vim.schedule(function()
    local ok, previous_directory = pcall(vim.fn.chdir, directory, "tabpage")
    if not ok or previous_directory == "" then
      vim.notify("Could not enter project directory: " .. (directory or "unknown"), vim.log.levels.WARN)
      return
    end
    local restored = false
    local observer = vim.api.nvim_create_autocmd("SessionLoadPost", {
      once = true,
      callback = function() restored = true end,
    })
    local previous = vim.api.nvim_get_current_buf()
    local scratch
    local success, err = pcall(function()
      local persistence = require("persistence")
      if vim.fn.haslocaldir(-1, -1, previous) == 1
          or vim.bo[previous].modified and (vim.fn.filereadable(persistence.current()) == 1
            or vim.fn.filereadable(persistence.current({ branch = false })) == 1) then
        -- Start the session from the selected directory and keep the previous buffer hidden.
        vim.cmd.enew({ mods = { hide = true, keepalt = true } })
        scratch = vim.api.nvim_get_current_buf()
      end
      persistence.load()
    end)
    if not success then vim.notify("Could not restore the project session: " .. tostring(err), vim.log.levels.WARN) end
    if not restored then
      vim.api.nvim_del_autocmd(observer)
      if scratch and vim.api.nvim_get_current_buf() == scratch then
        vim.api.nvim_set_current_buf(previous)
      end
      Snacks.picker.files({ cwd = directory })
    end
  end)
end

local oil_columns = {}
if not plain_icons then
  oil_columns[#oil_columns + 1] = "icon"
end
if vim.fn.has("win32") == 0 then
  oil_columns[#oil_columns + 1] = "permissions"
end
oil_columns[#oil_columns + 1] = "size"

return {
  -- ─── Harpoon 2 (Working-Set Navigation) ──────────────────────
  {
    "ThePrimeagen/harpoon",
    branch = "harpoon2",
    dependencies = { "nvim-lua/plenary.nvim" },
    keys = harpoon_keys,
    config = function()
      require("core.harpoon").setup()
    end,
  },

  -- ─── Oil.nvim (Primary Filesystem Interface) ─────────────────
  {
    "stevearc/oil.nvim",
    dependencies = { "nvim-tree/nvim-web-devicons" },
    lazy = not directory_start,
    init = function(plugin)
      if directory_start or not plugin.installed then
        return
      end
      local group = vim.api.nvim_create_augroup("OilDirectoryBootstrap", { clear = true })
      local function load_and_replay(ev)
        vim.api.nvim_del_augroup_by_id(group)
        if require("core.pack").load("oil.nvim") then
          vim.api.nvim_exec_autocmds(ev.event, { group = "Oil", buf = ev.buf, modeline = false })
        end
      end
      vim.api.nvim_create_autocmd("BufAdd", {
        group = group,
        nested = true,
        callback = function(ev)
          if ev.file ~= "" and vim.fn.isdirectory(ev.file) == 1 then
            load_and_replay(ev)
          end
        end,
      })
      vim.api.nvim_create_autocmd("BufReadCmd", {
        group = group,
        pattern = { "oil://*", "oil-ssh://*" },
        nested = true,
        callback = load_and_replay,
      })
      vim.api.nvim_create_autocmd("User", {
        group = group,
        pattern = "PackLoad",
        callback = function(ev)
          if ev.data == "oil.nvim" then
            vim.api.nvim_del_augroup_by_id(group)
          end
        end,
      })
    end,
    keys = {
      { "<leader>E", "<cmd>Oil --float<cr>", desc = "Open floating file explorer" },
      { "<leader>fe", function() require("oil").open(require("core.project").root()) end, desc = "Explore project root" },
      { "<leader>pe", function() require("oil").open(require("core.project").root()) end, desc = "Explore project root" },
      { "<leader>e", "<cmd>Oil<cr>", desc = "Open file explorer (Oil)" },
      {
        "<leader>fR",
        function()
          vim.ui.input({ prompt = "SSH destination (user@host or alias): " }, function(host)
            if not host or host == "" then return end
            if not host:match("^[%w_][%w_.@:-]*$") then
              vim.notify("Enter an SSH host or alias", vim.log.levels.WARN)
              return
            end
            require("oil").open("oil-ssh://" .. host .. "/")
          end)
        end,
        desc = "Browse remote files (SSH)",
      },
      { "-", "<cmd>Oil<cr>", desc = "Open parent directory" },
    },
    cmd = "Oil",
    opts = {
      default_file_explorer = true,
      columns = oil_columns,
      buf_options = {
        buflisted = false,
        bufhidden = "hide",
      },
      win_options = {
        wrap = false,
        signcolumn = "no",
        cursorcolumn = false,
        foldcolumn = "0",
        spell = false,
        list = false,
        conceallevel = 3,
        concealcursor = "nvic",
      },
      delete_to_trash = true,
      skip_confirm_for_simple_edits = true,
      prompt_save_on_select_new_entry = true,
      cleanup_delay_ms = 2000,
      lsp_file_methods = {
        timeout_ms = 1000,
        autosave_changes = false,
      },
      constrain_cursor = "editable",
      watch_for_changes = true,
      keymaps = {
        ["g?"] = "actions.show_help",
        ["<CR>"] = "actions.select",
        ["<C-v>"] = { "actions.select", opts = { vertical = true }, desc = "Open in vsplit" },
        ["<C-s>"] = { "actions.select", opts = { horizontal = true }, desc = "Open in hsplit" },
        ["<C-t>"] = { "actions.select", opts = { tab = true }, desc = "Open in new tab" },
        ["<C-p>"] = "actions.preview",
        ["<C-c>"] = "actions.close",
        ["q"] = "actions.close",
        ["<C-r>"] = "actions.refresh",
        ["-"] = "actions.parent",
        ["_"] = "actions.open_cwd",
        ["`"] = "actions.cd",
        ["~"] = { "actions.cd", opts = { scope = "tab" }, desc = ":tcd to the directory" },
        ["gs"] = "actions.change_sort",
        ["gx"] = "actions.open_external",
        ["g."] = "actions.toggle_hidden",
        ["g\\"] = "actions.toggle_trash",
      },
      use_default_keymaps = false,
      view_options = {
        show_hidden = true,
        is_hidden_file = function(name, _)
          return vim.startswith(name, ".")
        end,
        is_always_hidden = function(name, _)
          return name == ".." or name == ".git"
        end,
        natural_order = true,
        case_insensitive = false,
        sort = {
          { "type", "asc" },
          { "name", "asc" },
        },
      },
      float = {
        padding = 2,
        max_width = 90,
        max_height = 0,
        border = "rounded",
        win_options = {
          winblend = 0,
        },
      },
    },
  },

  -- ─── Snacks.nvim (Picker, Dashboard, Notifier, Terminal) ─────
  {
    "folke/snacks.nvim",
    priority = 1000,
    lazy = false,
    init = dashboard.init,
    opts = {
      dashboard = dashboard.opts,
      input = { enabled = true },
      picker = {
        enabled = true,
        ui_select = true,
        icons = { files = { enabled = not plain_icons } },
        sources = { projects = { finder = find_projects, confirm = open_project } },
      },
      scope = { enabled = true },
      terminal = {
        win = {
          keys = { term_normal = false },
          on_win = function(win)
            -- Closing the live terminal during ExitPre can stall Neovim shutdown.
            -- Let Neovim terminate the job as part of its normal exit instead.
            -- Snacks registers its window events after this callback.
            win.events = vim.tbl_filter(function(event)
              return event.event ~= "ExitPre"
            end, win.events)
          end,
        },
      },
      lazygit = { enabled = true },
      notifier = { enabled = true, style = "compact" },
      quickfile = { enabled = true },
      statuscolumn = { enabled = true },
    },
    config = function(_, opts)
      require("snacks").setup(opts)
    end,
    keys = {
      { "<C-/>", toggle_float_terminal, desc = "Toggle project terminal" },
      { "<C-_>", toggle_float_terminal, desc = "Toggle project terminal" },
      { "<leader>th", function()
        toggle_project_terminal("bottom", 2)
      end, desc = "Toggle horizontal project terminal" },
      { "<leader>tv", function()
        toggle_project_terminal("right", 3)
      end, desc = "Toggle vertical project terminal" },
      { "<leader>f/", function() Snacks.picker.lines() end, desc = "Find line in buffer" },
      { "<leader>ff", function() Snacks.picker.files({ cwd = require("core.project").root(), hidden = true }) end, desc = "Find files" },
      { "<leader>pf", function() Snacks.picker.files({ cwd = require("core.project").root(), hidden = true }) end, desc = "Find project files" },
      { "<leader>fg", function() Snacks.picker.grep({ cwd = require("core.project").root() }) end, desc = "Live grep" },
      { "<leader>pg", function() Snacks.picker.grep({ cwd = require("core.project").root() }) end, desc = "Grep in project" },
      { "<leader>fb", function() Snacks.picker.buffers() end, desc = "Find buffers" },
      { "<leader>fh", function() Snacks.picker.help() end, desc = "Help tags" },
      { "<leader>fr", function() Snacks.picker.recent() end, desc = "Recent files" },
      { "<leader>fd", function() Snacks.picker.diagnostics() end, desc = "Diagnostics" },
      { "<leader>fw", function() Snacks.picker.grep_word() end, desc = "Find word under cursor" },
      { "<leader>fk", function() Snacks.picker.keymaps() end, desc = "Keymaps" },
      { "<leader>fc", function() Snacks.picker.commands() end, desc = "Commands" },
      { "<leader>fm", function() Snacks.picker.marks() end, desc = "Marks" },
      { "<leader>fs", function() Snacks.picker.lsp_symbols() end, desc = "Document symbols" },
      { "<leader>fS", function() Snacks.picker.lsp_workspace_symbols() end, desc = "Workspace symbols" },
      { "<leader>fG", git_picker("git_files"), desc = "Find tracked files" },
      { "<leader>fp", function() Snacks.picker.projects() end, desc = "Switch project" },
      { "<leader>pp", function() Snacks.picker.projects() end, desc = "Switch project" },
      { "<leader>fj", function() Snacks.picker.jumps() end, desc = "Jump history" },
      { "<leader>gH", git_picker("git_log_file"), desc = "Git file history" },
      { "<leader>gc", git_picker("git_log"), desc = "Git commits" },
      { "<leader>gt", git_picker("git_status"), desc = "Git status" },
      { "<leader><leader>", function() Snacks.picker.resume() end, desc = "Resume last search" },
      { "<leader>un", function() Snacks.notifier.hide() end, desc = "Dismiss notifications" },
      { "<leader>snl", "<cmd>messages 1<cr>", desc = "Last editor message" },
      { "<leader>snh", function() Snacks.notifier.show_history() end, desc = "Notification history" },
      { "<leader>sna", "<cmd>messages<cr>", desc = "Editor messages" },
      { "<leader>snd", function() Snacks.notifier.hide() end, desc = "Dismiss notifications" },
      { "<leader>gg", in_git_repository(function(opts) return Snacks.lazygit(opts) end), desc = "Lazygit" },
      { "<leader>gl", in_git_repository(function(opts) return Snacks.lazygit.log(opts) end), desc = "Lazygit log" },
    },
  },

  -- ─── Flash ───────────────────────────────────────────────────
  {
    "folke/flash.nvim",
    opts = {},
    keys = {
      { "s", mode = { "x", "o" }, function() require("flash").jump() end, desc = "Flash jump" },
      { "S", mode = { "x", "o" }, function() require("flash").treesitter() end, desc = "Flash treesitter" },
      { "r", mode = "o", function() require("flash").remote() end, desc = "Remote Flash" },
      { "R", mode = { "o", "x" }, function() require("flash").treesitter_search() end, desc = "Treesitter search" },
      { "<c-s>", mode = { "c" }, function() require("flash").toggle() end, desc = "Toggle Flash search" },
    },
  },

  -- ─── Tmux Split Navigator ────────────────────────────────────
  {
    "christoomey/vim-tmux-navigator",
    cmd = { "TmuxNavigateLeft", "TmuxNavigateDown", "TmuxNavigateUp", "TmuxNavigateRight" },
    keys = {
      { "<C-h>", "<cmd>TmuxNavigateLeft<cr>", desc = "Navigate left (tmux-aware)" },
      { "<C-j>", "<cmd>TmuxNavigateDown<cr>", desc = "Navigate down (tmux-aware)" },
      { "<C-k>", "<cmd>TmuxNavigateUp<cr>", desc = "Navigate up (tmux-aware)" },
      { "<C-l>", "<cmd>TmuxNavigateRight<cr>", desc = "Navigate right (tmux-aware)" },
    },
    init = function()
      vim.g.tmux_navigator_no_mappings = 1
      vim.g.tmux_navigator_save_on_switch = 2
      vim.g.tmux_navigator_disable_when_zoomed = 1
    end,
  },

  -- ─── Persistence (Sessions) ──────────────────────────────────
  {
    "folke/persistence.nvim",
    event = "BufReadPre",
    keys = {
      { "<leader>qs", function() require("persistence").load() end, desc = "Restore session" },
      { "<leader>ql", function() require("persistence").load({ last = true }) end, desc = "Restore last session" },
      { "<leader>qd", function() require("persistence").stop() end, desc = "Don't save current session" },
      { "<leader>ss", function() require("persistence").load() end, desc = "Restore session" },
      { "<leader>sl", function() require("persistence").load({ last = true }) end, desc = "Restore last session" },
      { "<leader>sd", function() require("persistence").stop() end, desc = "Don't save current session" },
    },
    opts = {
      options = { "buffers", "curdir", "tabpages", "winsize", "help", "globals", "skiprtp" },
    },
  },
}

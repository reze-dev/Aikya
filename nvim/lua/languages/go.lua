local M = {}
local tags_by_project = {}

local function scope(path)
  path = vim.fs.normalize(path)
  return (vim.env.GOWORK ~= "off" and vim.fs.root(path, "go.work"))
    or vim.fs.root(path, "go.mod") or path
end

local function tags_for(path)
  local tags = tags_by_project[scope(path)]
  if tags == nil then
    return vim.g.go_build_tags
  end
  return tags
end

function M.build_flag(path)
  local tags = tags_for(path)
  return type(tags) == "string" and tags ~= "" and ("-tags=" .. tags) or nil
end

function M.apply_build_flags(settings, path)
  local tags = tags_for(path)
  if tags == nil then
    return
  end
  settings.gopls = settings.gopls or {}
  local flags = vim.tbl_filter(function(flag)
    return not vim.startswith(flag, "-tags=")
  end, settings.gopls.buildFlags or {})
  if type(tags) == "string" and tags ~= "" then
    flags[#flags + 1] = "-tags=" .. tags
  end
  settings.gopls.buildFlags = flags
end

function M.command(root, action, args)
  local command = { "go", action }
  -- The Go toolchain may attempt VCS stamping for a main package even in a
  -- standalone module. Preserve normal stamping in Git worktrees.
  if not require("core.project").git_root(root) then
    command[#command + 1] = "-buildvcs=false"
  end
  local flag = M.build_flag(root)
  if flag then
    command[#command + 1] = flag
  end
  return vim.list_extend(command, args)
end

function M.modify_json_tags(add)
  local executable = vim.fn.exepath("gomodifytags")
  if executable == "" then
    vim.notify("Install gomodifytags to edit Go struct tags", vim.log.levels.WARN)
    return
  end
  local buf = vim.api.nvim_get_current_buf()
  local file = vim.api.nvim_buf_get_name(buf)
  if file == "" or file:find("\n", 1, true) then
    vim.notify("Open a named Go file to edit its struct tags", vim.log.levels.WARN)
    return
  end
  local tick = vim.api.nvim_buf_get_changedtick(buf)
  local row, col = unpack(vim.api.nvim_win_get_cursor(0))
  local offset = vim.api.nvim_buf_get_offset(buf, row - 1) + col
  local source = table.concat(vim.api.nvim_buf_get_lines(buf, 0, -1, false), "\n") .. "\n"
  local command = { executable, "-modified", "-file", file, "-offset", tostring(offset), "-format", "json" }
  vim.list_extend(command, add and { "-add-tags", "json", "-transform", "snakecase", "-add-options", "json=omitempty" }
    or { "-remove-tags", "json" })

  vim.system(command, { stdin = ("%s\n%d\n%s"):format(file, #source, source), text = true }, vim.schedule_wrap(function(result)
    if not vim.api.nvim_buf_is_loaded(buf) or vim.api.nvim_buf_get_changedtick(buf) ~= tick
      or vim.api.nvim_buf_get_name(buf) ~= file or not vim.bo[buf].modifiable then return end
    local ok, patch = pcall(vim.json.decode, result.stdout or "")
    if result.code ~= 0 or not ok or type(patch) ~= "table" or type(patch.start) ~= "number"
      or type(patch["end"]) ~= "number" or not vim.islist(patch.lines) then
      vim.notify("Could not edit Go struct tags: " .. vim.trim(result.stderr or ""), vim.log.levels.WARN)
      return
    end
    vim.api.nvim_buf_set_lines(buf, patch.start - 1, patch["end"], true, patch.lines)
  end))
end

function M.implement_interface()
  local executable = vim.fn.exepath("impl")
  if executable == "" then
    vim.notify("Install impl to generate Go interface methods", vim.log.levels.WARN)
    return
  end
  local buf = vim.api.nvim_get_current_buf()
  local file = vim.api.nvim_buf_get_name(buf)
  local ok, node = pcall(vim.treesitter.get_node, { bufnr = buf })
  while ok and node and node:type() ~= "type_spec" do node = node:parent() end
  local name = ok and node and node:field("name")[1]
  local declaration = name and node:parent()
  if file == "" or not declaration or declaration:parent():type() ~= "source_file" then
    vim.notify("Place the cursor inside a package-level Go type declaration", vim.log.levels.INFO)
    return
  end
  local _, _, end_row, end_col = declaration:range()
  local insert_at = end_row + (end_col > 0 and 1 or 0)
  local receiver = vim.treesitter.get_node_text(name, buf)
  local tick = vim.api.nvim_buf_get_changedtick(buf)
  local function unchanged()
    return vim.api.nvim_buf_is_loaded(buf) and vim.bo[buf].modifiable
      and vim.api.nvim_buf_get_changedtick(buf) == tick and vim.api.nvim_buf_get_name(buf) == file
  end
  vim.ui.input({ prompt = "Implement interface (e.g. io.Reader): " }, function(interface)
    interface = vim.trim(interface or "")
    if interface == "" or not unchanged() then return end
    local dir = vim.fs.dirname(file)
    local command = { executable, "-dir", dir, "recv *" .. receiver, interface }
    vim.system(command, { cwd = dir, text = true }, vim.schedule_wrap(function(result)
      if not unchanged() then return end
      local generated = vim.trim(result.stdout or "")
      if result.code ~= 0 or generated == "" then
        vim.notify("Could not generate interface methods: " .. vim.trim(result.stderr or ""), vim.log.levels.WARN)
        return
      end
      local lines = vim.split(generated, "\n", { plain = true })
      table.insert(lines, 1, "")
      vim.api.nvim_buf_set_lines(buf, insert_at, insert_at, true, lines)
    end))
  end)
end

function M.setup()
  vim.api.nvim_create_autocmd("FileType", {
    group = vim.api.nvim_create_augroup("GoToolchain", { clear = true }),
    pattern = { "go", "gomod", "gowork" },
    callback = function(event)
      vim.api.nvim_buf_create_user_command(event.buf, "GoBuildTags", function(opts)
        local tags = vim.trim(opts.args or "")
        local file = vim.api.nvim_buf_get_name(event.buf)
        local root = scope(file ~= "" and vim.fs.dirname(file) or vim.fn.getcwd())
        tags_by_project[root] = tags ~= "" and tags ~= "clear" and tags or false
        for _, client in ipairs(vim.lsp.get_clients({ name = "gopls" })) do
          if client.root_dir and scope(client.root_dir) == root then
            M.apply_build_flags(client.settings, client.root_dir)
            client:notify("workspace/didChangeConfiguration", { settings = client.settings })
          end
        end
        vim.notify(
          tags_by_project[root] and ("Go build tags: " .. tags) or "Go build tags cleared",
          vim.log.levels.INFO
        )
      end, { nargs = "?", desc = "Set or clear Go build tags (updates :Build, :Run, and gopls)" })
    end,
  })
end

return M

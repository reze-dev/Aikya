local function check()
  vim.opt.runtimepath:prepend(vim.env.NVIM_SMOKE_CONFIG)
  local source = vim.env.NVIM_SMOKE_ROOT .. "/pack-source"
  local pack = require("core.pack")
  local warnings = {}
  vim.notify = function(message)
    warnings[#warnings + 1] = message
  end
  local events = {}
  vim.api.nvim_create_autocmd("User", {
    pattern = "PackLoad",
    callback = function(event)
      events[event.data] = true
    end,
  })
  local attempted = 0
  local downstream = false
  pack.setup({
    {
      name = "fixture-broken",
      src = source,
      cmd = "FixtureBroken",
      config = function()
        attempted = attempted + 1
        error("fixture setup failure")
      end,
    },
    {
      name = "fixture-dependent",
      src = source,
      lazy = true,
      dependencies = { { name = "fixture-broken", src = source } },
      config = function() downstream = true end,
    },
    { name = "fixture-healthy", src = source, lazy = true },
    {
      name = "fixture-completion",
      src = source,
      cmd = "FixtureComplete",
      config = function()
        vim.api.nvim_create_user_command("FixtureComplete", function() end, {
          nargs = 1,
          complete = function(lead)
            return vim.startswith("fixture-candidate", lead) and { "fixture-candidate" } or {}
          end,
        })
      end,
    },
    { name = "base46", src = source .. "-unavailable", lazy = true },
    { name = "fixture-alpha", src = source, event = "BufNewFile *.alpha" },
    { name = "fixture-beta", src = source, event = "BufNewFile *.beta" },
  })
  vim.cmd.edit("trigger.alpha")
  assert(pack.is_loaded("fixture-alpha") and not pack.is_loaded("fixture-beta"),
    "The first file pattern loaded an unrelated plugin")
  vim.cmd.edit("trigger.beta")
  assert(pack.is_loaded("fixture-beta"), "The second file pattern lost its trigger")
  assert(not pack.is_loaded("fixture-completion"), "The command plugin loaded before it was needed")
  local candidates = vim.fn.getcompletion("FixtureComplete fixture-c", "cmdline")
  assert(vim.deep_equal(candidates, { "fixture-candidate" }) and pack.is_loaded("fixture-completion"),
    "First-use command completion did not use the plugin's candidates")
  -- Exercise the real command stub and ensure it neither recurses nor replays.
  vim.cmd.FixtureBroken()
  assert(not pack.load({ "fixture-dependent", "fixture-healthy" }))
  assert(attempted == 1 and not downstream)
  assert(not pack.is_loaded("fixture-broken") and not pack.is_loaded("fixture-dependent"))
  assert(pack.is_loaded("fixture-healthy") and events["fixture-healthy"] and not events["fixture-broken"])
  assert(table.concat(warnings, "\n"):find("fixture setup failure", 1, true))
  assert(table.concat(warnings, "\n"):find("vim.pack setup warning", 1, true))
  require("core.theme").setup()
  assert(vim.g.colors_name == "habamax", "Missing Base46 did not select a built-in colorscheme")
  vim.cmd.enew()
  vim.api.nvim_buf_set_lines(0, 0, -1, false, { "Editing after a failed install" })
  assert(vim.api.nvim_get_current_line() == "Editing after a failed install")
  vim.cmd.PackStatus()
  assert(warnings[#warnings]:find("failed (setup)", 1, true))
  assert(warnings[#warnings]:find("failed (installation)", 1, true))
  print("Native vim.pack isolates setup and installation failures; editing works with a built-in theme")
end

local ok, err = xpcall(check, debug.traceback)
if not ok then
  io.stderr:write(err .. "\n")
  vim.cmd("cquit 1")
end
vim.cmd("qa!")

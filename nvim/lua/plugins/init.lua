local modules = {
  "plugins.ui",
  "plugins.navigation",
  "plugins.editor",
  "plugins.treesitter",
  "plugins.completion",
  "plugins.lsp",
  "plugins.formatting",
  "plugins.git",
  "plugins.debugging",
  "plugins.testing",
  "plugins.languages",
}

local specs = {}
for _, mod in ipairs(modules) do
  local result = require(mod)
  if type(result) == "table" then
    if result[1] and type(result[1]) == "string" then
      specs[#specs + 1] = result
    else
      for _, entry in ipairs(result) do
        specs[#specs + 1] = entry
      end
    end
  end
end

return specs

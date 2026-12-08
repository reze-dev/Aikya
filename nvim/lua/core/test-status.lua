local function refresh_statusline()
  if package.loaded.lualine then
    require("lualine").refresh({ place = { "statusline" } })
  end
end

local function results_by_file(client, adapter, files, results)
  local by_file, file_results = {}, {}
  for id, result in pairs(results) do
    local node = client:get_position(id, { adapter = adapter })
    local position = node and node:data()
    if position and files[position.path] then
      if position.type == "test" then
        local has_subtest_result, failed_subtest = false, false
        for _, child in ipairs(node:children()) do
          local subtest = child:data()
          local child_result = subtest.type == "test" and results[subtest.id]
          if child_result then
            has_subtest_result = true
            failed_subtest = failed_subtest or child_result.status == "failed"
          end
        end
        -- Count a parent failure when no child's failure can account for it.
        if not has_subtest_result or (result.status == "failed" and not failed_subtest) then
          local counts = by_file[position.path] or { passed = 0, failed = 0, skipped = 0 }
          if counts[result.status] ~= nil then counts[result.status] = counts[result.status] + 1 end
          by_file[position.path] = counts
        end
      elseif position.type == "file" then
        file_results[position.path] = result.status
      end
    end
  end
  return by_file, file_results
end

return function(client)
  local active, latest_by_file = {}, {}
  client.listeners.run = function(adapter, root, positions)
    local runs = active[adapter] or {}
    active[adapter] = runs
    local run = { files = {}, positions = positions }
    runs[root] = run
    for _, id in ipairs(positions) do
      local node = client:get_position(id, { adapter = adapter })
      local position = node and node:data()
      if position and position.type ~= "dir" then
        run.files[position.path] = true
        latest_by_file[position.path] = run
      end
    end
    vim.schedule(function()
      for path in pairs(run.files) do
        local buf = vim.fn.bufnr(path)
        if buf > 0 and latest_by_file[path] == run then
          vim.b[buf].ide_test_status = "TEST"
          vim.b[buf].ide_test_counts = nil
        end
      end
      refresh_statusline()
    end)
  end

  client.listeners.results = function(adapter, results, partial)
    local runs = active[adapter]
    if partial or not runs then return end
    local running = {}
    for _, item in ipairs(client:running_positions()) do
      if item.adapter == adapter then running[item.position:data().id] = true end
    end
    local finished_files = {}
    for root, run in pairs(runs) do
      -- Directory runs may be broken into file specs and omit the directory result.
      local finished = not running[root] and (results[root] or next(results) == nil
        or vim.iter(run.positions):any(function(id) return results[id] ~= nil end))
      if finished then
        runs[root] = nil
        for path in pairs(run.files) do
          if latest_by_file[path] == run then finished_files[path] = run end
        end
      end
    end
    if next(runs) == nil then active[adapter] = nil end
    if next(finished_files) == nil then return end
    local by_file, file_results = results_by_file(client, adapter, finished_files, results)
    vim.schedule(function()
      for path, run in pairs(finished_files) do
        local buf = vim.fn.bufnr(path)
        if latest_by_file[path] == run then
          latest_by_file[path] = nil
          if buf > 0 then
            local counts = by_file[path] or { passed = 0, failed = 0, skipped = 0 }
            local aggregate = file_results[path]
            vim.b[buf].ide_test_status = (counts.failed > 0 or aggregate == "failed") and "TEST FAILED"
              or (counts.passed > 0 or aggregate == "passed") and "TEST OK" or "TEST SKIPPED"
            vim.b[buf].ide_test_counts = counts
          end
        end
      end
      refresh_statusline()
    end)
  end

  return {}
end

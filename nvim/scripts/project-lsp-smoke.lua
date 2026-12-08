local function check()
  local fixture = assert(vim.env.NVIM_SMOKE_ROOT) .. "/project-lsp"
  local python = vim.uv.fs_realpath(vim.fn.exepath("python3"))
  assert(python, "The project LSP fixture requires Python 3")
  local function write(path, lines)
    vim.fn.mkdir(vim.fs.dirname(path), "p")
    assert(vim.fn.writefile(lines, path) == 0)
  end
  local server = fixture .. "/server"
  write(server, vim.split([=[#!/usr/bin/env python3
import json
import os
import sys

if sys.argv[1:] == ["--version"]:
    print("Version 5.9.3" if "/legacy/node_modules/" in sys.argv[0] else "Version 7.0.2")
    sys.exit(0)

stdin, stdout = sys.stdin.buffer, sys.stdout.buffer
while True:
    headers = {}
    while line := stdin.readline().strip():
        key, value = line.split(b":", 1)
        headers[key] = value.strip()
    if b"Content-Length" not in headers:
        break
    message = json.loads(stdin.read(int(headers[b"Content-Length"])))
    method = message.get("method")
    if method == "exit":
        break
    if "id" not in message:
        continue
    result = None
    if method == "initialize":
        result = {"capabilities": {"completionProvider": {}, "textDocumentSync": 1}}
    elif method == "textDocument/completion":
        result = [{"label": "project_server", "detail": json.dumps([sys.argv, os.getcwd()])}]
    body = json.dumps({"jsonrpc": "2.0", "id": message["id"], "result": result}).encode()
    stdout.write(f"Content-Length: {len(body)}\r\n\r\n".encode() + body)
    stdout.flush()
]=], "\n", { plain = true }))
  assert(vim.uv.fs_chmod(server, 493))
  local function link(path, target)
    vim.fn.mkdir(vim.fs.dirname(path), "p")
    assert(vim.uv.fs_symlink(target or server, path))
    return path
  end
  local bin = fixture .. "/path"
  link(bin .. "/python3", python)
  local git = vim.fn.exepath("git")
  if git ~= "" then link(bin .. "/git", vim.uv.fs_realpath(git)) end
  local global_json = link(bin .. "/vscode-json-language-server")
  link(bin .. "/docker-compose-langserver")
  local legacy_server = link(bin .. "/typescript-language-server")
  link(bin .. "/tsc")
  local repo = fixture .. "/workspace with spaces"
  write(repo .. "/.git/HEAD", { "ref: refs/heads/main" })
  local node_bin = repo .. "/node_modules/.bin/"
  local local_json = link(node_bin .. "vscode-json-language-server")
  local local_compose = link(node_bin .. "docker-compose-langserver")
  local local_ansible = link(node_bin .. "ansible-language-server")
  local local_bash = link(node_bin .. "bash-language-server")
  local local_tsc = link(node_bin .. "tsc")
  local child = repo .. "/packages/web"
  write(child .. "/package.json", { "{}" })
  write(child .. "/config/service.json", { "{}" })
  write(child .. "/settings.json", { "{}" })
  write(child .. "/index.ts", { "export const n = 1" })
  write(child .. "/library.js", { "export const n = 1" })
  local sibling = repo .. "/packages/other"
  write(sibling .. "/package.json", { "{}" })
  write(sibling .. "/settings.json", { "{}" })
  local sibling_json = link(sibling .. "/node_modules/.bin/vscode-json-language-server")
  local isolated = fixture .. "/isolated"
  write(isolated .. "/.git/HEAD", { "ref: refs/heads/main" })
  write(isolated .. "/settings.json", { "{}" })
  write(isolated .. "/script.sh", { "#!/bin/bash" })
  link(fixture .. "/node_modules/.bin/bash-language-server")
  local compose = repo .. "/deploy"
  write(compose .. "/compose.yaml", { "services: {}" })
  write(compose .. "/compose.override.yaml", { "services: {}" })
  local ansible = repo .. "/automation"
  write(ansible .. "/ansible.cfg", { "[defaults]" })
  write(ansible .. "/site.yml", { "- hosts: all" })
  write(repo .. "/maintenance.sh", { "#!/bin/bash" })
  local workspace = fixture .. "/non-git"
  local yaml = workspace .. "/packages/app"
  write(workspace .. "/pnpm-workspace.yaml", { "packages:", "  - packages/*" })
  write(yaml .. "/package.json", { "{}" })
  write(yaml .. "/values.yaml", { "value: true" })
  local local_yaml = link(workspace .. "/node_modules/.bin/yaml-language-server")
  local legacy = fixture .. "/legacy"
  write(legacy .. "/package-lock.json", { "{}" })
  write(legacy .. "/index.ts", { "export const n = 1" })
  link(legacy .. "/node_modules/.bin/tsc")
  local standalone = fixture .. "/standalone"
  write(standalone .. "/tsconfig.json", { "{}" })
  write(standalone .. "/src/index.ts", { "export const n = 1" })
  local standalone_tsc = link(standalone .. "/node_modules/.bin/tsc")
  local nested_repo = legacy .. "/embedded"
  write(nested_repo .. "/.git/HEAD", { "ref: refs/heads/main" })
  write(nested_repo .. "/index.ts", { "export const n = 1" })
  local nested_tsc = link(nested_repo .. "/node_modules/.bin/tsc")
  local deno = child .. "/deno"
  write(deno .. "/deno.json", { "{}" })
  write(deno .. "/index.ts", { "export const n = 1" })

  local function open(path)
    vim.cmd.edit(vim.fn.fnameescape(path))
    return vim.api.nvim_get_current_buf()
  end
  local function probe(path, name, root, binary, ...)
    local buf = open(path)
    local client
    assert(vim.wait(4000, function()
      local clients = vim.lsp.get_clients({ bufnr = buf, name = name })
      client = clients[1]
      return #clients == 1
    end), name .. " did not attach to " .. path)
    assert(client.root_dir == root, name .. " chose " .. tostring(client.root_dir))
    local response = assert(client:request_sync("textDocument/completion", {
      textDocument = vim.lsp.util.make_text_document_params(buf),
      position = { line = 0, character = 0 },
    }, 3000, buf))
    local offered = response.result and response.result[1]
    assert(offered and offered.label == "project_server", name .. " did not serve completion")
    local launch = vim.json.decode(offered.detail)
    assert(vim.deep_equal(launch, { { binary, ... }, root }),
      name .. " launched the wrong executable, arguments or working directory: " .. vim.inspect(launch))
    assert(#vim.lsp.get_clients({ bufnr = buf, _uninitialized = true }) == 1, path .. " started duplicate clients")
    return client.id
  end

  vim.env.PATH = bin
  local json_id = probe(child .. "/config/service.json", "jsonls", child, local_json, "--stdio")
  assert(probe(child .. "/settings.json", "jsonls", child, local_json, "--stdio") == json_id,
    "Another buffer in the same workspace started a second JSON client")
  assert(probe(sibling .. "/settings.json", "jsonls", sibling, sibling_json, "--stdio") ~= json_id,
    "A sibling package did not get its own JSON client and executable")
  assert(probe(isolated .. "/settings.json", "jsonls", isolated, global_json, "--stdio") ~= json_id,
    "An unrelated project reused the first project's JSON client")
  probe(compose .. "/compose.override.yaml", "docker_compose_language_service", compose, local_compose, "--stdio")
  probe(ansible .. "/site.yml", "ansiblels", ansible, local_ansible, "--stdio")
  probe(repo .. "/maintenance.sh", "bashls", repo, local_bash, "start")
  probe(yaml .. "/values.yaml", "yamlls", yaml, local_yaml, "--stdio")
  local isolated_bash = open(isolated .. "/script.sh")
  vim.lsp.config.bashls.root_dir(isolated_bash, function()
    error("A Bash server outside the Git workspace was offered to an isolated project")
  end)
  print("Workspace-local JSON, Compose, Ansible, Bash and YAML servers served completion with scoped fallback")

  local typescript_id = probe(child .. "/index.ts", "tsc", repo, local_tsc, "--lsp", "--stdio")
  assert(probe(child .. "/library.js", "tsc", repo, local_tsc, "--lsp", "--stdio") == typescript_id,
    "JavaScript and TypeScript did not share the native workspace client")
  probe(legacy .. "/index.ts", "ts_ls", legacy, legacy_server, "--stdio")
  probe(standalone .. "/src/index.ts", "tsc", standalone, standalone_tsc, "--lsp", "--stdio")
  probe(nested_repo .. "/index.ts", "tsc", nested_repo, nested_tsc, "--lsp", "--stdio")
  local deno_buf = open(deno .. "/index.ts")
  for _, name in ipairs({ "tsc", "ts_ls" }) do
    vim.lsp.config[name].root_dir(deno_buf, function()
      error(name .. " was offered to a nested Deno project")
    end)
  end
  print("TypeScript selected native and legacy servers, scoped workspace roots, and excluded Deno")
end

local ok, err = xpcall(check, debug.traceback)
if not ok then
  io.stderr:write(err .. "\n")
  vim.cmd("cquit 1")
end
vim.cmd("qa!")

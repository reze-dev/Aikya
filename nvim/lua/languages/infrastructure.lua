local M = {}

function M.ansible_root(path)
  return vim.fs.root(vim.fs.dirname(path), { "ansible.cfg", ".ansible-lint", "roles", "group_vars", "host_vars" })
end

function M.filetypes()
  local function helm_template(path)
    local chart = vim.fs.root(vim.fs.dirname(path), "Chart.yaml")
    local relative = chart and vim.fs.relpath(chart, path)
    if relative and vim.startswith(relative, "templates/") then
      return "helm"
    end
  end

  local function yaml(path, buf)
    if path:match("/%.github/workflows/") or vim.fs.basename(path) == ".gitlab-ci.yml" then
      return "yaml"
    end
    local directory = vim.fs.dirname(path)
    local chart = vim.fs.root(directory, "Chart.yaml")
    if chart then
      if vim.startswith(vim.fs.relpath(chart, path) or "", "templates/") then
        return "helm"
      end
      if vim.fs.basename(path):match("^values.*%.ya?ml$") then
        return "yaml.helm-values"
      end
    end
    if path:match("/k8s/") or path:match("/kubernetes/") or path:match("%.k8s%.ya?ml$")
      or path:match("/openshift/") or path:match("%.openshift%.ya?ml$") then
      return "yaml"
    end
    if M.ansible_root(path) then
      if buf and vim.api.nvim_buf_is_valid(buf) then
        local api_version, kind
        for _, line in ipairs(vim.api.nvim_buf_get_lines(buf, 0, 80, false)) do
          api_version = api_version or line:match("^apiVersion:%s*[^%s#]")
          kind = kind or line:match("^kind:%s*[^%s#]")
          if api_version and kind then return "yaml" end
        end
      end
      return "yaml.ansible"
    end
    return "yaml"
  end

  vim.filetype.add({
    extension = {
      mdx = "markdown.mdx",
      service = "systemd",
      socket = "systemd",
      timer = "systemd",
      target = "systemd",
      mount = "systemd",
      automount = "systemd",
      swap = "systemd",
      path = "systemd",
      slice = "systemd",
      scope = "systemd",
      container = "systemd",
      network = "systemd",
      netdev = "systemd",
      link = "systemd",
      tf = "terraform",
      tfvars = "terraform-vars",
    },
    filename = {
      Containerfile = "dockerfile",
      Jenkinsfile = "groovy",
      ["compose.yaml"] = "yaml.docker-compose",
      ["compose.yml"] = "yaml.docker-compose",
      ["docker-compose.yaml"] = "yaml.docker-compose",
      ["docker-compose.yml"] = "yaml.docker-compose",
      ["docker-bake.hcl"] = "hcl",
      [".gitconfig"] = "gitconfig",
    },
    pattern = {
      [".*/Containerfile[^/]*"] = "dockerfile",
      [".*/Dockerfile[^/]*"] = "dockerfile",
      [".*/Jenkinsfile%.[^/]+"] = "groovy",
      [".*/git/config"] = "gitconfig",
      [".*/systemd/.*%.conf"] = "systemd",
      [".*/[^/]+%.d/[^/]+%.conf"] = function(path)
        local unit = vim.fs.basename(vim.fs.dirname(path)):match("^(.*)%.d$")
        if unit and vim.filetype.match({ filename = "/" .. unit }) == "systemd" then
          return "systemd"
        end
      end,
      [".*/docker%-compose[._%-][^/]*%.ya?ml"] = { "yaml.docker-compose", { priority = 20 } },
      [".*/compose[._%-][^/]*%.ya?ml"] = { "yaml.docker-compose", { priority = 20 } },
      [".*/[^/]+%.ya?ml"] = { yaml, { priority = 10 } },
      [".*/templates/.*%.tpl"] = helm_template,
      [".*/templates/NOTES%.txt"] = helm_template,
    },
  })
end

function M.json_settings()
  return {
    json = {
      validate = { enable = true },
      schemas = {
        { fileMatch = { "package.json" }, url = "https://json.schemastore.org/package.json" },
        { fileMatch = { "tsconfig.json", "tsconfig.*.json" }, url = "https://json.schemastore.org/tsconfig.json" },
        { fileMatch = { "jsconfig.json" }, url = "https://json.schemastore.org/jsconfig.json" },
        {
          fileMatch = { ".nvim-tasks.json" },
          schema = {
            type = "object",
            additionalProperties = { type = "array", minItems = 1, items = { type = "string" } },
          },
        },
      },
    },
  }
end

function M.yaml_settings()
  return {
    redhat = { telemetry = { enabled = false } },
    yaml = {
      schemaStore = {
        enable = true,
        url = "https://www.schemastore.org/api/json/catalog.json",
      },
      schemas = {
        kubernetes = {
          "**/k8s/**/*.yaml",
          "**/k8s/**/*.yml",
          "**/kubernetes/**/*.yaml",
          "**/kubernetes/**/*.yml",
          "**/*.k8s.yaml",
          "**/*.k8s.yml",
        },
        ["https://json.schemastore.org/github-workflow.json"] = "**/.github/workflows/*",
        ["https://gitlab.com/gitlab-org/gitlab/-/raw/master/app/assets/javascripts/editor/schema/ci.json"] = "**/.gitlab-ci.yml",
      },
      validate = true,
      format = { enable = true },
    },
  }
end

return M

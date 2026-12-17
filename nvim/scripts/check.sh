#!/bin/sh
set -eu

config=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
data=$(nvim --headless -u NONE -i NONE '+lua io.write(vim.fn.stdpath("data"))' '+qa!')
fixture=$(mktemp -d)
trap 'rm -rf -- "$fixture"' EXIT
export XDG_CONFIG_HOME="$fixture/cfg"
export XDG_DATA_HOME="$fixture/data" XDG_STATE_HOME="$fixture/state" NVIM_SMOKE_ROOT="$fixture" NVIM_SMOKE_CONFIG="$config"
mkdir -p "$XDG_CONFIG_HOME"
ln -s -- "$config" "$XDG_CONFIG_HOME/nvim"
mkdir -p "$XDG_DATA_HOME/nvim" "$fixture/project/sub" "$fixture/other"
for dir in site mason treesitter; do
  if [ -d "$data/$dir" ]; then
    ln -s -- "$data/$dir" "$XDG_DATA_HOME/nvim/$dir"
  fi
done
git init -q "$fixture/project"
git init -q "$fixture/other"
printf 'fixture\n' > "$fixture/project/sub/one.txt"
printf 'fixture\n' > "$fixture/project/sub/two.txt"
printf 'fixture\n' > "$fixture/other/other.txt"
git -C "$fixture/project" add sub
git -C "$fixture/project" -c user.name=Fixture -c user.email=fixture@example.invalid \
  -c core.hooksPath=/dev/null commit -qm fixture --no-gpg-sign

cd "$config"
nvim --headless -i NONE '+lua dofile("scripts/lock-check.lua")' '+qa!'
mkdir -p "$fixture/pack-source"
git -C "$fixture/pack-source" init -q
git -C "$fixture/pack-source" -c user.name=Fixture -c user.email=fixture@example.invalid \
  -c core.hooksPath=/dev/null commit -qm fixture --allow-empty --no-gpg-sign
XDG_DATA_HOME="$fixture/pack-data" XDG_CONFIG_HOME="$fixture/pack-config" XDG_CACHE_HOME="$fixture/pack-cache" \
  nvim --headless -u NONE -i NONE '+lua dofile("scripts/pack-failure-smoke.lua")'
nvim --headless -i NONE '+lua dofile("scripts/smoke.lua")'
nvim --headless -i NONE '+lua dofile("scripts/format-save-smoke.lua")'
nvim --headless -i NONE '+lua dofile("scripts/bigfile-smoke.lua")'
nvim --headless -i NONE '+lua dofile("scripts/project-picker-smoke.lua")'
nvim --headless -i NONE '+lua dofile("scripts/workflow-smoke.lua")'
NVIM_SMOKE_RESTART=1 nvim --headless -i NONE '+lua dofile("scripts/workflow-smoke.lua")'
timeout -k 2s 10s nvim --headless -i NONE \
  '+lua dofile("scripts/terminal-smoke.lua")'
nvim --headless -i NONE '+lua dofile("scripts/lint-smoke.lua")'
(
  cd "$fixture/project"
  nvim --headless -i NONE . '+lua if not vim.wait(5000, function() return vim.bo.filetype == "oil" and vim.api.nvim_buf_line_count(0) >= 1 and require("oil").get_entry_on_line(0,1) ~= nil end) then vim.cmd("cquit 1") end; print("Directory startup passed")' '+qa!'
)

mkdir -p "$fixture/completion" "$fixture/completion-source"
touch "$fixture/completion/blink_path_fixture.txt"
touch "$fixture/completion-source/project_path_asset.toml" "$fixture/completion/project_path_other.toml"
(
  cd "$fixture/completion"
  for mode in first-insert first-insert-after-cmdline insert-burst cmdline-burst \
    cmdline plugin-cmdline picker-input snippet snippet-input snippet-menu dismiss insert-path; do
    NVIM_SMOKE_COMPLETION_MODE="$mode" timeout 20s nvim --headless -i NONE \
      '+lua dofile(vim.env.NVIM_SMOKE_CONFIG .. "/scripts/completion-interaction-smoke.lua")'
  done
)

if command -v docker-compose-langserver >/dev/null 2>&1; then
  printf 'services:\n  app:\n    \n' > "$fixture/completion/compose.override.yaml"
  (
    cd "$fixture/completion"
    NVIM_SMOKE_COMPLETION_MODE=compose timeout 20s nvim --headless -i NONE compose.override.yaml \
      '+lua dofile(vim.env.NVIM_SMOKE_CONFIG .. "/scripts/completion-interaction-smoke.lua")'
  )
fi

if [ "${NVIM_SMOKE_TERRAFORM:-0}" = 1 ]; then
  module="$fixture/project/components/pet"
  mkdir -p "$module"
  cat > "$module/main.tf" <<'HCL'
terraform {
  required_providers {
    random = {
      source  = "hashicorp/random"
      version = "= 3.7.2"
    }
  }
}

resource "random_pet" "probe" {
  # Completion is tested on this line.
}
HCL
  (
    cd "$module"
    terraform init -input=false -backend=false -no-color
  )
  (
    cd "$fixture/project"
    NVIM_SMOKE_COMPLETION_MODE=terraform timeout 45s nvim --headless -i NONE components/pet/main.tf \
      '+lua dofile(vim.env.NVIM_SMOKE_CONFIG .. "/scripts/completion-interaction-smoke.lua")'
  )
fi

make_typescript_fixture() {
  mkdir -p "$1"
  printf '{"compilerOptions":{"module":"commonjs"}}\n' > "$1/tsconfig.json"
  printf 'export const n = 1;\nexport const exportedValue = 2;\n' > "$1/original.ts"
  printf 'import { n } from "./original";\nconsole.log(n);\n' > "$1/main.ts"
  printf 'import * as fixture from "./original";\nfixture.\n' > "$1/completion.ts"
  git init -q "$1"
}

check_typescript() {
  export NVIM_SMOKE_TYPESCRIPT_SERVER="$1"
  NVIM_SMOKE_COMPLETION_MODE=typescript timeout 20s nvim --headless -i NONE completion.ts \
    '+lua dofile(vim.env.NVIM_SMOKE_CONFIG .. "/scripts/completion-interaction-smoke.lua")'
  timeout 20s nvim --headless -i NONE main.ts \
    '+lua dofile(vim.env.NVIM_SMOKE_CONFIG .. "/scripts/oil-lsp-smoke.lua")'
}

if [ "${NVIM_SMOKE_OIL_LSP:-0}" = 1 ]; then
  make_typescript_fixture "$fixture/typescript"
  (
    cd "$fixture/typescript"
    check_typescript ts_ls
  )
fi

if [ -n "${NVIM_SMOKE_TSC_BIN:-}" ]; then
  make_typescript_fixture "$fixture/typescript-native"
  (
    cd "$fixture/typescript-native"
    mkdir -p node_modules/.bin
    ln -s "$NVIM_SMOKE_TSC_BIN" node_modules/.bin/tsc
    check_typescript tsc
  )
fi

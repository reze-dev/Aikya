#!/bin/sh
set -eu

config=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
data=$(nvim --headless -u NONE -i NONE '+lua io.write(vim.fn.stdpath("data"))' '+qa!')
cache=$(nvim --headless -u NONE -i NONE '+lua io.write(vim.fn.stdpath("cache"))' '+qa!')
fixture=$(mktemp -d)
trap 'rm -rf -- "$fixture"' EXIT

export XDG_CONFIG_HOME="${XDG_CONFIG_HOME:-$fixture/cfg}"
export XDG_DATA_HOME="${XDG_DATA_HOME:-$fixture/data}"
export XDG_STATE_HOME="$fixture/state"
export XDG_CACHE_HOME="${XDG_CACHE_HOME:-$fixture/cache}"
export NVIM_SMOKE_ROOT="$fixture"
export NVIM_SMOKE_CONFIG="$config"

if [ ! -e "$XDG_CONFIG_HOME/nvim" ]; then
  mkdir -p "$XDG_CONFIG_HOME"
  ln -s "$config" "$XDG_CONFIG_HOME/nvim"
fi
if [ ! -e "$XDG_DATA_HOME/nvim/site" ] && [ -d "$data/site" ]; then
  mkdir -p "$XDG_DATA_HOME/nvim"
  ln -s "$data/site" "$XDG_DATA_HOME/nvim/site"
  [ -d "$data/treesitter" ] && ln -s "$data/treesitter" "$XDG_DATA_HOME/nvim/treesitter"
fi

mkdir -p "$fixture/infra/helm/templates" "$fixture/infra/ansible/roles" "$fixture/navproj" "$fixture/c_gdb/build" "$fixture/pymod/mypkg"
touch "$fixture/infra/Containerfile" "$fixture/infra/docker-compose.yml" "$fixture/infra/app.service" \
  "$fixture/infra/.env.prod" "$fixture/infra/plain.yaml" "$fixture/infra/helm/Chart.yaml" \
  "$fixture/infra/helm/values.yaml" "$fixture/infra/helm/templates/deploy.yaml" \
  "$fixture/infra/ansible/ansible.cfg" "$fixture/infra/ansible/site.yml"
printf 'alpha\n' > "$fixture/navproj/alpha.txt"
git -C "$fixture/navproj" init -q

printf '#include <stdio.h>\nint main(void) {\n int value = 41;\n value++;\n printf("%%d\\n", value);\n return 0;\n}\n' > "$fixture/c_gdb/main.c"
printf 'all:\n\tcc -g -O0 -o build/prog main.c\n' > "$fixture/c_gdb/Makefile"
cc -g -O0 "$fixture/c_gdb/main.c" -o "$fixture/c_gdb/build/prog"

printf 'print("PKG_OK")\n' > "$fixture/pymod/mypkg/__main__.py"
touch "$fixture/pymod/mypkg/__init__.py"
printf '[project]\nname = "pymod"\nversion = "0.1.0"\n' > "$fixture/pymod/pyproject.toml"
printf '{"hello":["echo","TASK_OK"]}\n' > "$fixture/pymod/.nvim-tasks.json"

# Prime cache once, then test warm startup & lazy boundaries.
nvim --headless -i NONE '+qa!'
NVIM_OVERHAUL_MODE=startup nvim --headless -i NONE "+lua dofile('$config/scripts/verify-overhaul.lua')"
NVIM_OVERHAUL_MODE=all nvim --headless -i NONE "+lua dofile('$config/scripts/verify-overhaul.lua')"
nvim --headless -i NONE '+lua dofile(vim.env.NVIM_SMOKE_CONFIG .. "/scripts/project-lsp-smoke.lua")'

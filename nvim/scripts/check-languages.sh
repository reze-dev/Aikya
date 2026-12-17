#!/bin/sh
set -eu

config=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
fixture=$(mktemp -d)
trap 'rm -rf -- "$fixture"' EXIT
export XDG_CONFIG_HOME="$fixture/cfg"
export XDG_STATE_HOME="$fixture/state"
mkdir -p "$XDG_CONFIG_HOME"
ln -s -- "$config" "$XDG_CONFIG_HOME/nvim"
mkdir -p "$fixture/go" "$fixture/python" "$fixture/rust/src" "$fixture/cpp"
printf 'module example.com/smoke\n\ngo 1.22\n' > "$fixture/go/go.mod"
printf 'package main\n\n// square returns x multiplied by itself.\nfunc square(x int) int { return x*x }\nfunc main() { _ = square(2) }\n' > "$fixture/go/main.go"
printf '[project]\nname = "fixture"\nversion = "0.1.0"\n' > "$fixture/python/pyproject.toml"
printf 'def square(x: int) -> int:\n    return x*x\n\nsquare(2)\n' > "$fixture/python/main.py"
printf '[package]\nname = "ide_smoke"\nversion = "0.1.0"\nedition = "2021"\n\n[features]\nsmoke-feature = []\n' > "$fixture/rust/Cargo.toml"
printf 'fn square(x: i32) -> i32 { x*x }\nfn main() { let _ = square(2); }\n' > "$fixture/rust/src/main.rs"
printf 'CompileFlags:\n  Add: [-std=c++20]\n' > "$fixture/cpp/.clangd"
printf 'int square(int x) { return x*x; }\nint main() { return square(2); }\n' > "$fixture/cpp/main.cpp"

run() {
  (
    cd "$fixture/$1"
    NVIM_SMOKE_CONFIG="$config" NVIM_SMOKE_SERVER="$3" nvim --headless -i NONE \
      --cmd 'lua vim.g.smoke_filetypes = 0; vim.api.nvim_create_autocmd("FileType", { callback = function() vim.g.smoke_filetypes = vim.g.smoke_filetypes + 1 end })' "$2" \
      '+lua dofile(vim.env.NVIM_SMOKE_CONFIG .. "/scripts/lsp-smoke.lua")'
  )
}

run go main.go gopls
run python main.py basedpyright
run rust src/main.rs rust-analyzer
run cpp main.cpp clangd

run_completion() {
  (
    cd "$fixture/$1"
    NVIM_SMOKE_CONFIG="$config" NVIM_SMOKE_SERVER="$3" NVIM_SMOKE_COMPLETION_MODE=language \
      NVIM_SMOKE_FILE="$2" nvim --headless -i NONE '+lua dofile(vim.env.NVIM_SMOKE_CONFIG .. "/scripts/completion-smoke.lua")'
  )
}

python3 -m venv --without-pip "$fixture/python/.venv"
site_packages=$("$fixture/python/.venv/bin/python" -c 'import sysconfig; print(sysconfig.get_path("purelib"))')
printf 'def square(value: int) -> int:\n    return value * value\n' > "$site_packages/ide_smoke_dependency.py"
printf 'import ide_smoke_dependency\n\nide_smoke_dependency.square(2)\n' > "$fixture/python/use_dependency.py"
NVIM_SMOKE_DEFINITION="$site_packages/ide_smoke_dependency.py" run_completion python use_dependency.py basedpyright
run_completion go main.go gopls
run_completion rust src/main.rs rust-analyzer
run_completion cpp main.cpp clangd
(
  cd "$fixture/go"
  for mode in path snippet late-attach cached-utf8 cached-utf16 cached-utf32; do
    NVIM_SMOKE_CONFIG="$config" NVIM_SMOKE_COMPLETION_MODE="$mode" nvim --headless -i NONE \
      '+lua dofile(vim.env.NVIM_SMOKE_CONFIG .. "/scripts/completion-smoke.lua")'
  done
)

(
  cd "$fixture/go"
  for mode in accept enter docs manual dismiss slow-lsp project-words undo first-input go-autoimport \
    go-switch-during-accept go-switch-before-timeout go-type-during-accept \
    semantic-brackets semantic-brackets-switch semantic-brackets-type; do
    NVIM_SMOKE_CONFIG="$config" NVIM_SMOKE_COMPLETION_MODE="$mode" nvim --headless -i NONE main.go \
      '+lua dofile(vim.env.NVIM_SMOKE_CONFIG .. "/scripts/completion-smoke.lua")'
  done
)

run_action() {
  (
    cd "$fixture/$1"
    NVIM_SMOKE_CONFIG="$config" NVIM_SMOKE_ACTION="$3" nvim --headless -i NONE "$2" \
      '+lua dofile(vim.env.NVIM_SMOKE_CONFIG .. "/scripts/build-smoke.lua")'
  )
}

printf 'package main\n\nimport "testing"\n\nfunc TestSquare(t *testing.T) { if square(2) != 4 { t.Fatal("square") } }\n' > "$fixture/go/main_test.go"
printf '\n#[cfg(test)]\nmod tests {\n    use super::*;\n    #[test]\n    fn square_works() { assert_eq!(square(2), 4); }\n}\n' >> "$fixture/rust/src/main.rs"
printf 'all:\n\tcc -g -o fixture main.c\ndebug validate:\n\ttouch $@\n' > "$fixture/cpp/Makefile"
cp "$fixture/cpp/main.cpp" "$fixture/cpp/main.c"
printf 'import sys\n\nprint(sys.executable)\n' > "$fixture/python/run.py"

run_action go main.go build
cat > "$fixture/go/.nvim-tasks.json" <<'JSON'
{"ok":["sh","-c","exit 0"],"missing":["nvim-smoke-nonexistent-tool"],"signal":["sh","-c","kill -TERM $$"],"stubborn":["sh","-c","trap '' TERM; sleep 4 & child=$!; touch task-ready; wait \"$child\""]}
JSON
run_action go main.go task-failure
printf 'package main\n\ntype Record struct {\n\tOldName string\n}\n' > "$fixture/go/record.go"
run_action go record.go go-generators
run_action go record.go go-impl
printf 'package main\n\nimport "os"\n\nfunc check() error {\n\t_, err := os.Open("fixture")\n\treturn nil\n}\n' > "$fixture/go/check.go"
run_action go check.go go-iferr
rm -- "$fixture/go/check.go"
run_action go main_test.go test
run_action go main_test.go test-output-order
mkdir -p "$fixture/go/package" "$fixture/go/sibling"
printf 'package pkg\nimport "testing"\nfunc TestPackage(t *testing.T) {\n t.Run("first", func(t *testing.T) {})\n t.Run("second", func(t *testing.T) {})\n}\n' > "$fixture/go/package/package_test.go"
printf 'package sibling\nimport "testing"\nfunc TestSibling(t *testing.T) {\n t.Run("child", func(t *testing.T) {})\n t.Fatal("sibling test ran")\n}\n' > "$fixture/go/sibling/sibling_test.go"
run_action go package/package_test.go test-scopes
mkdir -p "$fixture/go/slow"
cat > "$fixture/go/slow/pending_test.go" <<'GO'
package slow

import (
  "os"
  "testing"
  "time"
)

func TestEarly(t *testing.T) {}

func TestPending(t *testing.T) {
  if err := os.WriteFile("started", nil, 0600); err != nil {
    t.Fatal(err)
  }
  deadline := time.Now().Add(25 * time.Second)
  for time.Now().Before(deadline) {
    if _, err := os.Stat("release"); err == nil {
      return
    }
    time.Sleep(20 * time.Millisecond)
  }
  t.Fatal("the fixture did not release the slow test")
}
GO
run_action go slow/pending_test.go test-overlap
mkdir -p "$fixture/go-tags/peer" "$fixture/go-tags/sibling"
printf 'module example.com/tags\n\ngo 1.22\n' > "$fixture/go-tags/go.mod"
printf 'module example.com/peer\n\ngo 1.22\n' > "$fixture/go-tags/peer/go.mod"
printf 'go 1.22\n\nuse (\n .\n ./peer\n)\n' > "$fixture/go-tags/go.work"
printf 'package main\nfunc main() { feature() }\n' > "$fixture/go-tags/main.go"
printf '//go:build feature\n\npackage main\nfunc feature() { println("FEATURE_RUN") }\n' > "$fixture/go-tags/feature.go"
printf 'package peer\nfunc Enabled() { feature() }\n' > "$fixture/go-tags/peer/peer.go"
printf '//go:build feature\n\npackage peer\nfunc feature() {}\n' > "$fixture/go-tags/peer/feature.go"
printf '//go:build feature\n\npackage main\n\nimport "testing"\n\nfunc TestFeature(t *testing.T) { feature() }\n' > "$fixture/go-tags/main_test.go"
printf 'package sibling\n\nimport "testing"\n\nfunc TestFeature(t *testing.T) { t.Fatal("ran the wrong package") }\n' > "$fixture/go-tags/sibling/sibling_test.go"
run_action go-tags main.go go-tags
run_action rust src/main.rs build
printf '\n#[cfg(not(feature = "smoke-feature"))]\ncompile_error!("enable smoke-feature");\n' > "$fixture/rust/src/feature_probe.rs"
printf '\nmod feature_probe;\n' >> "$fixture/rust/src/main.rs"
run_action rust src/main.rs cargo-options
sed -i '/^mod feature_probe;$/d' "$fixture/rust/src/main.rs"
run_action rust src/main.rs test
run_action rust src/main.rs test-crate
mkdir -p "$fixture/cargo-workspace/app/src" "$fixture/cargo-workspace/other/src"
printf '[workspace]\nmembers = ["app", "other"]\nresolver = "2"\n' > "$fixture/cargo-workspace/Cargo.toml"
printf '[package]\nname = "app"\nversion = "0.1.0"\nedition = "2021"\n\n[features]\nsmoke-feature = []\n' > "$fixture/cargo-workspace/app/Cargo.toml"
printf '[package]\nname = "other"\nversion = "0.1.0"\nedition = "2021"\n' > "$fixture/cargo-workspace/other/Cargo.toml"
printf 'fn main() {}\n' > "$fixture/cargo-workspace/other/src/main.rs"
printf 'fn main() {\n println!("FEATURE={}; ARG={}", cfg!(feature = "smoke-feature"), std::env::args().nth(1).unwrap());\n}\n' > "$fixture/cargo-workspace/app/src/main.rs"
run_action cargo-workspace app/src/main.rs cargo-run
run_action cpp main.c build
run_action cpp main.c build-targets
if command -v ninja >/dev/null 2>&1; then
  mkdir -p "$fixture/ninja"
  cp "$fixture/cpp/main.c" "$fixture/ninja/main.c"
  printf 'rule mark\n  command = touch $out\nbuild debug: mark\nbuild validate: mark\n' > "$fixture/ninja/build.ninja"
  run_action ninja main.c build-targets
fi
run_action python run.py python-run

mkdir -p "$fixture/uv-workspace/member"
touch "$fixture/uv-workspace/uv.lock"
cp "$fixture/python/pyproject.toml" "$fixture/python/run.py" "$fixture/uv-workspace/member/"
python3 -m venv --without-pip "$fixture/uv-workspace/custom-env"
external_packages=$("$fixture/uv-workspace/custom-env/bin/python" -c 'import sysconfig; print(sysconfig.get_path("purelib"))')
printf 'external_choice = 42\n' > "$external_packages/ide_smoke_dependency.py"
NVIM_SMOKE_PYTHON="$fixture/uv-workspace/custom-env/bin/python" run_action python use_dependency.py python-switch
(
  cd "$fixture/go"
  UV_PROJECT_ENVIRONMENT=custom-env NVIM_SMOKE_PYTHON="$fixture/uv-workspace/custom-env/bin/python" \
    NVIM_SMOKE_CONFIG="$config" NVIM_SMOKE_ACTION=python-run nvim --headless -i NONE "$fixture/uv-workspace/member/run.py" \
    '+lua dofile(vim.env.NVIM_SMOKE_CONFIG .. "/scripts/build-smoke.lua")'
)

(
  cd "$fixture/rust"
  NVIM_SMOKE_CONFIG="$config" timeout 25s nvim --headless -i NONE \
    '+lua dofile(vim.env.NVIM_SMOKE_CONFIG .. "/scripts/statusline-indexing.lua")'
)

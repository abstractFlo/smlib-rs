#!/usr/bin/env bash
# Shows that SMLIB_SYS_STORE keeps the library once for all profiles and checkouts, and never links an
# old one: builds smlib-sys in two copies of this checkout and says each time whether C++ was compiled.
#   scripts/check-store.sh [target]     about five builds of SMLib, and 1 GB in target/ while it runs
set -euo pipefail
cd "$(dirname "$0")/.."
trial=$PWD/target/check-store
target=${1:-$(rustc -vV | sed -n 's/^host: //p')}
rm -rf "$trial" && mkdir -p "$trial"
trap 'rm -rf "$trial"' EXIT
export SMLIB_SYS_STORE=$trial/store
for checkout in one two; do
  mkdir "$trial/$checkout"
  tar -c --exclude=./target --exclude=./.git . | tar -x -C "$trial/$checkout"
done

failed=0
expect() { # compiled|linked, checkout, profile, what this shows
  local folder=$trial/$2/build found=linked
  rm -rf "$folder"
  cargo build --quiet --locked --manifest-path "$trial/$2/Cargo.toml" -p smlib-sys --profile "$3" --target "$target" \
    --target-dir "$folder"
  # the shim is part of every build of the library
  [[ -z $(find "$folder" -name '*shim.o*') ]] || found=compiled
  if [[ $found == "$1" ]]; then echo "ok: $4: $found"; else echo "WRONG: $4: $found, not $1"; failed=1; fi
}

expect compiled one release "the first build"
expect linked one bench "another profile"
expect linked two release "another checkout"
echo "// changed" >>"$trial/two/smlib-sys/shim/shim.cpp"
expect compiled two release "a changed line in the shim"
echo "// changed" >>"$trial/two/source/SMLib/inc/$(ls source/SMLib/inc | head -1)"
expect compiled two release "a changed line in a source"
expect linked one release "the checkout without the change"
CXXFLAGS=-DCHANGED expect compiled one release "another flag"
# cc finds the compiler for WebAssembly by itself, under this name
compiler=c++
[[ $target != *emscripten ]] || compiler=em++
CXX=$compiler expect linked one release "the same compiler, named by CXX"
CXX="$compiler -DCHANGED" expect compiled one release "a flag within CXX"
exit "$failed"

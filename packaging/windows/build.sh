#!/bin/sh
# Produit l'installeur Windows depuis Linux.
# Debian, Ubuntu : sudo apt install nsis gcc-mingw-w64-x86-64
#                  rustup target add x86_64-pc-windows-gnu
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
target=x86_64-pc-windows-gnu
build=${CARGO_TARGET_DIR:-$root/target}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
output=$build/schola-sumeriana-$version-installation.exe

cargo build --manifest-path "$root/Cargo.toml" --release --locked --target "$target"
cd "$here"
makensis -V2 -INPUTCHARSET UTF8 "-DVERSION=$version" \
    "-DBINARY=$build/$target/release/schola-sumeriana.exe" "-DOUTPUT=$output" schola-sumeriana.nsi
echo "Installeur : $output"

#!/bin/sh
# Buduje program dla Windows i kladzie go w download/ razem z opisem, po ktorym programy poznaja nowa wersje.
set -e
cd "$(dirname "$0")/.."
cargo build --release --target x86_64-pc-windows-gnu --bin Konta
cp "${CARGO_TARGET_DIR:-target}/x86_64-pc-windows-gnu/release/Konta.exe" ../download/Konta.exe
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
size=$(wc -c < ../download/Konta.exe | tr -d ' ')
sum=$(sha256sum ../download/Konta.exe | cut -d' ' -f1)
printf '{ "version": "%s", "size": %s, "sha256": "%s" }\n' "$version" "$size" "$sum" > ../download/wersja.json
cat ../download/wersja.json

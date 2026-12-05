#!/bin/sh
# Compile md2print pour Linux et produit dist/*.deb et dist/*.tar.gz.
# À lancer à la racine du dépôt, sur Linux (ou dans le conteneur Docker : voir README).
set -e
VERSION="$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -1)"
ARCH="$(uname -m)"
cargo build --release --locked
mkdir -p dist
# Paquet .deb
command -v cargo-deb >/dev/null 2>&1 || cargo install cargo-deb --locked
cargo deb --no-build --output dist/
# Archive portable avec script d'installation
STAGE="dist/md2print-$VERSION-linux-$ARCH"
rm -rf "$STAGE"; mkdir -p "$STAGE"
cp target/release/md2print packaging/linux/md2print.desktop packaging/md2print.png packaging/linux/install.sh README.md LICENSE assets/fonts/LICENSE-DejaVu.txt "$STAGE/"
mkdir -p "$STAGE/docs" && cp docs/screenshot.png "$STAGE/docs/"
chmod +x "$STAGE/install.sh" "$STAGE/md2print"
tar -C dist -czf "$STAGE.tar.gz" "$(basename "$STAGE")"
rm -rf "$STAGE"
ls -l dist

#!/bin/sh
# Installe md2print depuis l'archive .tar.gz.
#   ./install.sh            -> pour l'utilisateur courant (~/.local)
#   sudo ./install.sh       -> pour tout le système (/usr/local)
#   ./install.sh --uninstall  (ou sudo ./install.sh --uninstall)
set -e
HERE="$(cd "$(dirname "$0")" && pwd)"
if [ "$(id -u)" = "0" ]; then PREFIX="${PREFIX:-/usr/local}"; else PREFIX="${PREFIX:-$HOME/.local}"; fi
BIN="$PREFIX/bin"
APPS="$PREFIX/share/applications"
ICONS="$PREFIX/share/icons/hicolor/256x256/apps"

if [ "$1" = "--uninstall" ]; then
    rm -f "$BIN/md2print" "$APPS/md2print.desktop" "$ICONS/md2print.png"
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APPS" 2>/dev/null || true
    echo "md2print désinstallé de $PREFIX"
    exit 0
fi

mkdir -p "$BIN" "$APPS" "$ICONS"
install -m 755 "$HERE/md2print" "$BIN/md2print"
install -m 644 "$HERE/md2print.desktop" "$APPS/md2print.desktop"
install -m 644 "$HERE/md2print.png" "$ICONS/md2print.png"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APPS" 2>/dev/null || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q "$PREFIX/share/icons/hicolor" 2>/dev/null || true

echo "md2print installé dans $BIN"
case ":$PATH:" in *":$BIN:"*) ;; *) echo "Attention : $BIN n'est pas dans votre PATH." ;; esac
command -v google-chrome >/dev/null 2>&1 || command -v chromium >/dev/null 2>&1 || command -v chromium-browser >/dev/null 2>&1 \
    || command -v microsoft-edge >/dev/null 2>&1 || command -v brave-browser >/dev/null 2>&1 \
    || echo "Pour la sortie PDF, installez Chromium, Google Chrome, Edge ou Brave."

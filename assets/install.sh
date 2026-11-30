#!/bin/sh
# Installs Nautix for the current user (no root needed).
set -e
cd "$(dirname "$0")"
mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications" "$HOME/.local/share/icons/hicolor/256x256/apps"
install -m 755 nautix "$HOME/.local/bin/nautix"
install -m 644 nautix.desktop "$HOME/.local/share/applications/nautix.desktop"
install -m 644 nautix.png "$HOME/.local/share/icons/hicolor/256x256/apps/nautix.png"
command -v update-desktop-database >/dev/null && update-desktop-database "$HOME/.local/share/applications" || true
echo "Nautix installed. Make sure ~/.local/bin is in your PATH."

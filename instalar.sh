#!/bin/sh
set -eu
cd "$(dirname "$0")"
mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications"
install -m755 nitrotask "$HOME/.local/bin/nitrotask"
cat > "$HOME/.local/share/applications/nitrotask.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=NitroTask Ultra Lite
Comment=Monitor de processos
Exec="$HOME/.local/bin/nitrotask"
Icon=utilities-system-monitor
Terminal=false
Categories=System;Monitor;
DESKTOP
if [ -x nitrotask-sensors ]; then
  install -m755 nitrotask-sensors "$HOME/.local/bin/"
fi

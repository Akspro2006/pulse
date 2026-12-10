#!/bin/sh
# Installs a Pulse built with `cargo build --release` for everyone on this machine, and sets up
# the permissions it needs (see docs/linux.md). Run from anywhere: sudo packaging/linux/install.sh
# Untested on real hardware: please report what happens (docs/linux.md, "Reporting").
set -eu

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
BIN=${CARGO_TARGET_DIR:-$ROOT/target}/release/pulse
GROUP=pulse-acer
PREFIX=/usr/local

if [ "$(id -u)" -ne 0 ]; then
	echo "Run this with sudo: sudo $0" >&2
	exit 1
fi
if [ ! -x "$BIN" ]; then
	echo "No Pulse build at $BIN. Build it first (as yourself, not root): cargo build --release" >&2
	exit 1
fi

install -Dm755 "$BIN" "$PREFIX/bin/pulse"
install -Dm755 "$HERE/pulse-acer-perms" "$PREFIX/lib/pulse-acer/pulse-acer-perms"
install -Dm644 "$HERE/60-pulse-acer.rules" /etc/udev/rules.d/60-pulse-acer.rules
install -Dm644 "$HERE/pulse-acer.desktop" "$PREFIX/share/applications/pulse-acer.desktop"
install -Dm644 "$ROOT/ui/icons/app.png" "$PREFIX/share/icons/hicolor/64x64/apps/pulse-acer.png"
install -Dm644 "$HERE/pulse-acer.service" "$PREFIX/lib/systemd/user/pulse-acer.service"

# the group that may change fans, power modes and keyboard lighting
getent group "$GROUP" >/dev/null || groupadd --system "$GROUP"
WHO=${SUDO_USER:-}
if [ -n "$WHO" ] && [ "$WHO" != root ]; then
	usermod -aG "$GROUP" "$WHO"
	echo "Added $WHO to the $GROUP group."
fi

# apply the rule now, without a reboot
udevadm control --reload
"$PREFIX/lib/pulse-acer/pulse-acer-perms"
udevadm trigger --sysname-match='acer-gkbbl*' 2>/dev/null || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q "$PREFIX/share/icons/hicolor" 2>/dev/null || true

cat <<MSG

Pulse is installed: $PREFIX/bin/pulse, and "Pulse" in your app menu.
  - Sign out and back in once, so your account picks up the $GROUP group.
  - To start Pulse in the tray at sign-in: turn on "Start at sign-in" in Pulse's settings,
    or run (as yourself): systemctl --user enable --now pulse-acer.service
  - What works depends on your kernel and modules: see docs/linux.md.
MSG

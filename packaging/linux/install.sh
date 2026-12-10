#!/bin/sh
# Installs Pulse for everyone on this machine and sets up the permissions it needs
# (see docs/linux.md, "Install and permissions"). Works from:
#   - the unpacked download:  sudo ./install.sh            (pulse is next to this script)
#   - a source checkout:      sudo packaging/linux/install.sh   (after cargo build --release)
#   - the AppImage:           sudo ./Pulse-x86_64.AppImage --install
#
#   --perms-only   only the permissions (udev rule, helper, group), not Pulse itself:
#                  for running the AppImage or a build from where it is
#                  (the AppImage: sudo ./Pulse-x86_64.AppImage --install-permissions)
#
# Untested on real hardware: please report what happens (docs/linux.md, "Reporting").
set -eu

HERE=$(cd "$(dirname "$0")" && pwd)
GROUP=pulse-acer
PREFIX=/usr/local
PERMS_ONLY=0

for a in "$@"; do
	case "$a" in
	--perms-only) PERMS_ONLY=1 ;;
	-h | --help)
		sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'
		exit 0
		;;
	*)
		echo "Unknown option: $a (try --help)" >&2
		exit 2
		;;
	esac
done

if [ "$(id -u)" -ne 0 ]; then
	echo "Run this with sudo: sudo $0 $*" >&2
	exit 1
fi

# The program: given by the AppImage, next to this script (download), or a source build.
BIN=
if [ -n "${PULSE_BIN:-}" ]; then
	BIN=$PULSE_BIN
elif [ -f "$HERE/pulse" ]; then
	BIN=$HERE/pulse
else
	ROOT=$(cd "$HERE/../.." && pwd)
	BIN=${CARGO_TARGET_DIR:-$ROOT/target}/release/pulse
fi
if [ "$PERMS_ONLY" -eq 0 ] && [ ! -x "$BIN" ]; then
	echo "No Pulse program at $BIN." >&2
	echo "From a source checkout, build it first (as yourself, not root): cargo build --release" >&2
	exit 1
fi

# ---- permissions: the udev rule, its helper, the group
install -Dm755 "$HERE/pulse-acer-perms" "$PREFIX/lib/pulse-acer/pulse-acer-perms"
install -Dm644 "$HERE/60-pulse-acer.rules" /etc/udev/rules.d/60-pulse-acer.rules
getent group "$GROUP" >/dev/null || groupadd --system "$GROUP"
WHO=${SUDO_USER:-}
if [ -n "$WHO" ] && [ "$WHO" != root ]; then
	if id -nG "$WHO" | tr ' ' '\n' | grep -qx "$GROUP"; then
		JOINED=0
	else
		usermod -aG "$GROUP" "$WHO"
		JOINED=1
		echo "Added $WHO to the $GROUP group."
	fi
else
	JOINED=0
	echo "Run this with sudo from your own account, so it can add you to the $GROUP group;"
	echo "or add yourself: sudo usermod -aG $GROUP <your user name>"
fi
# apply the rule now, without a reboot
udevadm control --reload 2>/dev/null || true
"$PREFIX/lib/pulse-acer/pulse-acer-perms"
udevadm trigger --sysname-match='acer-gkbbl*' 2>/dev/null || true

# ---- Pulse itself: program, menu entry, icons, user service
if [ "$PERMS_ONLY" -eq 0 ]; then
	install -Dm755 "$BIN" "$PREFIX/bin/pulse"
	install -Dm644 "$HERE/pulse-acer.desktop" "$PREFIX/share/applications/pulse-acer.desktop"
	for d in "$HERE"/icons/hicolor/*/apps; do
		size=$(basename "$(dirname "$d")")
		install -Dm644 "$d/pulse-acer.png" "$PREFIX/share/icons/hicolor/$size/apps/pulse-acer.png"
	done
	install -Dm644 "$HERE/pulse-acer.service" "$PREFIX/lib/systemd/user/pulse-acer.service"
	command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$PREFIX/share/icons/hicolor" 2>/dev/null || true
	command -v update-desktop-database >/dev/null && update-desktop-database -q "$PREFIX/share/applications" 2>/dev/null || true
fi

echo
if [ "$PERMS_ONLY" -eq 0 ]; then
	echo "Pulse is installed: $PREFIX/bin/pulse, and \"Pulse\" in your app menu."
else
	echo "Pulse's permissions are installed. Pulse itself stays where it is."
fi
if [ "$JOINED" -eq 1 ]; then
	echo "  - Sign out and back in once, so your session has the $GROUP group."
fi
if [ "$PERMS_ONLY" -eq 0 ]; then
	echo "  - To start Pulse in the tray at sign-in: turn on \"Start at sign-in\" in Pulse's settings,"
	echo "    or run (as yourself): systemctl --user enable --now pulse-acer.service"
fi
echo "  - What works depends on your kernel and modules: see docs/linux.md."
echo "  - To remove it again: ${PULSE_UNINSTALL_HINT:-sudo $HERE/uninstall.sh}"

#!/bin/sh
# Removes what install.sh put in place. Your settings in ~/.config/pulse-acer stay.
# Run: sudo packaging/linux/uninstall.sh
set -eu
PREFIX=/usr/local

if [ "$(id -u)" -ne 0 ]; then
	echo "Run this with sudo: sudo $0" >&2
	exit 1
fi
WHO=${SUDO_USER:-}
if [ -n "$WHO" ] && [ "$WHO" != root ]; then
	# stop and disable the user service, remove the autostart entry
	su - "$WHO" -c 'systemctl --user disable --now pulse-acer.service 2>/dev/null; rm -f "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/pulse-acer.desktop"' || true
fi
pkill -x pulse 2>/dev/null || true

rm -f "$PREFIX/bin/pulse" \
	"$PREFIX/share/applications/pulse-acer.desktop" \
	"$PREFIX/share/icons/hicolor/64x64/apps/pulse-acer.png" \
	"$PREFIX/lib/systemd/user/pulse-acer.service" \
	/etc/udev/rules.d/60-pulse-acer.rules
rm -rf "$PREFIX/lib/pulse-acer"
udevadm control --reload
getent group pulse-acer >/dev/null && groupdel pulse-acer || true
echo "Pulse is removed. The fans, power mode and lighting stay as they were last set until the next reboot."

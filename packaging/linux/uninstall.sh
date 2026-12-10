#!/bin/sh
# Removes what install.sh put in place (program, menu entry, icons, user service, udev rule,
# helper, group). Your settings in ~/.config/pulse-acer stay.
# Run: sudo ./uninstall.sh (download), sudo packaging/linux/uninstall.sh (source checkout),
# or sudo ./Pulse-x86_64.AppImage --uninstall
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
# Pulse's own program only (never PulseAudio's daemon, which is also called "pulse...")
pkill -x pulse 2>/dev/null || true

rm -f "$PREFIX/bin/pulse" \
	"$PREFIX/share/applications/pulse-acer.desktop" \
	"$PREFIX/lib/systemd/user/pulse-acer.service" \
	/etc/udev/rules.d/60-pulse-acer.rules
rm -f "$PREFIX"/share/icons/hicolor/*/apps/pulse-acer.png
rm -rf "$PREFIX/lib/pulse-acer"
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$PREFIX/share/icons/hicolor" 2>/dev/null || true
udevadm control --reload 2>/dev/null || true
if getent group pulse-acer >/dev/null; then
	groupdel pulse-acer || true
fi
echo "Pulse is removed. The fans, power mode and lighting stay as they were last set until the next reboot."

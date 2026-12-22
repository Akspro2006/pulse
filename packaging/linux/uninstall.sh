#!/bin/sh
# Removes what install.sh put in place (program, menu entry, icons, services, driver, udev rule,
# helper, group). Your settings in ~/.config/pulse-acer stay.
# Run: sudo /usr/local/lib/pulse-acer/uninstall.sh, or sudo ./Pulse-x86_64.AppImage --uninstall
set -eu
PREFIX=/usr/local
UNITS=/etc/systemd/system

if [ "$(id -u)" -ne 0 ]; then
	echo "Run this with sudo: sudo $0" >&2
	exit 1
fi
WHO=${SUDO_USER:-}
if [ -n "$WHO" ] && [ "$WHO" != root ]; then
	# stop and disable the user service, remove the autostart entry
	su - "$WHO" -c 'systemctl --user disable --now pulse-acer.service 2>/dev/null; rm -f "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/pulse-acer.desktop"' || true
	# give the desktop its own charging sounds back
	su - "$WHO" -c 'grep -rl --include="power-*.disabled" "Switched off by Pulse" "${XDG_DATA_HOME:-$HOME/.local/share}/sounds" 2>/dev/null | while IFS= read -r f; do rm -f "$f"; done' || true
	su - "$WHO" -c 'f="${XDG_DATA_HOME:-$HOME/.local/share}/pulse-acer-cinnamon-sounds"; [ -f "$f" ] || exit 0; while IFS= read -r k; do case "$k" in plug-enabled|unplug-enabled) DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/$(id -u)/bus" gsettings set org.cinnamon.sounds "$k" true;; esac; done < "$f"; rm -f "$f"' || true
fi
if [ -d /run/systemd/system ]; then
	systemctl disable -q --now pulse-acer-update.timer pulse-acer-update.path pulse-acer-gpu.path pulse-acer-keys.service 2>/dev/null || true
fi
# Pulse's own program only (never PulseAudio's daemon, which is also called "pulse...")
pkill -x pulse 2>/dev/null || true

modprobe -r pulse_acer 2>/dev/null || true
if command -v dkms >/dev/null; then
	for src in /usr/src/pulse-acer-*; do
		[ ! -d "$src" ] || dkms remove -m pulse-acer -v "${src##*-}" --all >/dev/null 2>&1 || true
	done
fi
rm -rf /usr/src/pulse-acer-* "$PREFIX/share/gnome-shell/extensions/pulse-acer@akspro2006.github.io" \
	"$PREFIX/lib/pulse-acer" /var/lib/pulse-acer
rm -f "$PREFIX/bin/pulse" \
	"$PREFIX/share/applications/pulse-acer.desktop" \
	"$PREFIX/lib/systemd/user/pulse-acer.service" \
	"$UNITS/pulse-acer-keys.service" "$UNITS/pulse-acer-update.service" \
	"$UNITS/pulse-acer-update.timer" "$UNITS/pulse-acer-update.path" \
	"$UNITS/pulse-acer-gpu.service" "$UNITS/pulse-acer-gpu.path" \
	/etc/modules-load.d/pulse-acer.conf /etc/modules-load.d/pulse-acer-keys.conf \
	/etc/udev/rules.d/60-pulse-acer.rules /etc/udev/hwdb.d/61-pulse-acer.hwdb
rm -f "$PREFIX"/share/icons/hicolor/*/apps/pulse-acer.png
[ ! -d /run/systemd/system ] || systemctl daemon-reload || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$PREFIX/share/icons/hicolor" 2>/dev/null || true
systemd-hwdb update 2>/dev/null || udevadm hwdb --update 2>/dev/null || true
udevadm control --reload 2>/dev/null || true
if getent group pulse-acer >/dev/null; then
	groupdel pulse-acer || true
fi
echo "Pulse is removed. The fans, power mode and lighting stay as they were last set until the next reboot."

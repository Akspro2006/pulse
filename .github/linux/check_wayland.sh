#!/bin/sh
# Can Pulse tell the app in front on each Wayland desktop? Runs the desktop without a screen,
# opens a terminal in it, and asks `pulse --check`. Usage: check_wayland.sh sway|kde|gnome
set -eu
PULSE=/usr/local/bin/pulse
XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_RUNTIME_DIR XDG_SESSION_TYPE=wayland LIBGL_ALWAYS_SOFTWARE=1
chmod 700 "$XDG_RUNTIME_DIR"
unset DISPLAY WAYLAND_DISPLAY
IN="$XDG_RUNTIME_DIR/inside.sh"
OUT=$PWD/check-$1.txt
cat >"$IN" <<EOS
#!/bin/sh
foot >/dev/null 2>&1 &
sleep 4
timeout 40 $PULSE --check >"$OUT" 2>&1
echo done >>"$OUT"
EOS
chmod +x "$IN"
case "$1" in
sway)
	export XDG_CURRENT_DESKTOP=sway WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman
	printf 'exec %s\n' "$IN" >"$XDG_RUNTIME_DIR/sway.conf"
	timeout 60 dbus-run-session -- sway -c "$XDG_RUNTIME_DIR/sway.conf" >desktop-sway.log 2>&1 &
	;;
kde)
	export XDG_CURRENT_DESKTOP=KDE KWIN_COMPOSE=Q
	timeout 60 dbus-run-session -- kwin_wayland --virtual --xwayland --width 1280 --height 720 "$IN" >desktop-kde.log 2>&1 &
	;;
gnome)
	export XDG_CURRENT_DESKTOP=GNOME
	timeout 60 dbus-run-session -- sh -c "
		gsettings set org.gnome.shell welcome-dialog-last-shown-version 999
		gsettings set org.gnome.shell enabled-extensions \"['pulse-acer@akspro2006.github.io']\"
		gnome-shell --headless --wayland-display=wayland-9 --virtual-monitor 1280x720 &
		sleep 10
		# it starts in the overview, where no app is in front
		gdbus call --session --dest org.gnome.Shell --object-path /org/gnome/Shell --method org.freedesktop.DBus.Properties.Set org.gnome.Shell OverviewActive '<false>'
		sleep 1
		WAYLAND_DISPLAY=wayland-9 '$IN'" >desktop-gnome.log 2>&1 &
	;;
esac
i=0
until grep -q '^done' "$OUT" 2>/dev/null; do
	i=$((i + 1))
	if [ "$i" -gt 58 ]; then
		echo "no answer from $1"
		cat "$OUT" 2>/dev/null || true
		tail -n 40 "desktop-$1.log"
		exit 1
	fi
	sleep 1
done
cat "$OUT"
grep -q '^app in front: Some("foot")' "$OUT" && grep -q '^open apps: .*"foot"' "$OUT" || {
	tail -n 40 "desktop-$1.log"
	exit 1
}

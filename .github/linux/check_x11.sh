#!/bin/sh
# `pulse --check` on an X11 desktop with sound, a player and a notification (GitHub Actions).
# Usage: dbus-run-session -- xvfb-run ... sh check_x11.sh <pulse program>
set -eu
HERE=$(dirname "$0")
openbox &
sleep 1
pulseaudio --daemonize --exit-idle-time=-1 -n -L "module-native-protocol-unix" -L "module-null-sink sink_name=test"
pactl set-default-sink test
pactl set-sink-volume test 40%
gst-launch-1.0 -q audiotestsrc freq=100 ! audioconvert ! pulsesink >/dev/null 2>&1 &
convert -size 64x64 xc:'#dc1414' /tmp/cover.png
python3 "$HERE/fake_desktop.py" /tmp/cover.png &
xterm &
sleep 2
timeout 15 dbus-monitor "interface='org.freedesktop.Notifications'" >/tmp/bus.txt 2>&1 &
for _ in 1 2 3 4; do
	sleep 2
	gdbus call --session --dest org.freedesktop.Notifications --object-path /org/freedesktop/Notifications \
		--method org.freedesktop.Notifications.Notify test 0 "" Hello There "[]" "{}" 1000
done &
"$1" --check --screen | tee /tmp/check.txt
want() {
	grep -Eq "$1" /tmp/check.txt || {
		echo "MISSING: $1"
		exit 1
	}
}
cat "${XDG_CONFIG_HOME:-$HOME/.config}/pulse-acer/pulse.log" 2>/dev/null | tail -5
head -20 /tmp/bus.txt
want '^desktop: X11, X server true'
want '^app in front: Some\("xterm"\)'
want '^open apps: .*"xterm"'
want '^volume: Some\(\(40, false\)\)'
want '^media: there true, playing true, cover colours Some\(\[\[2[0-9][0-9], '
want '^notifications seen: [1-9]'
want 'idle for Some'
want '^screen: [0-9]+x[0-9]+, X11'
want '^sound: audio: 48000 Hz, [1-9][0-9]{4,} samples, rms 0\.[0-9]*[1-9]'

#!/bin/sh
# Installs Pulse for everyone on this machine (see docs/linux.md, "Install"). Works from:
#   - the unpacked download:  sudo ./install.sh            (pulse is next to this script)
#   - a source checkout:      sudo packaging/linux/install.sh   (after cargo build --release)
#   - the AppImage:           sudo ./Pulse-x86_64.AppImage --install
#
#   --perms-only   only the permissions (udev rule, helper, group), not Pulse itself:
#                  for running the AppImage or a build from where it is
#   --no-deps      don't install packages (sound and screen tools, DKMS)
#   --no-driver    don't build Pulse's kernel driver
#   --no-updates   don't set up auto-update
#   --no-autostart don't start Pulse at sign-in (its Settings has the same switch)
#   --update       what the updater runs: new files only, nothing asked
#
# Untested on real hardware: please report what happens (docs/linux.md, "Reporting").
set -eu

HERE=$(cd "$(dirname "$0")" && pwd)
GROUP=pulse-acer
PREFIX=/usr/local
LIB=$PREFIX/lib/pulse-acer
STATE=/var/lib/pulse-acer
UNITS=/etc/systemd/system
DRIVER=1.1
PERMS_ONLY=0 DEPS=1 DRV=1 UPDATES=1 UPDATE=0 AUTOSTART=1

for a in "$@"; do
	case "$a" in
	--perms-only) PERMS_ONLY=1 DEPS=0 ;;
	--no-deps) DEPS=0 ;;
	--no-driver) DRV=0 ;;
	--no-updates) UPDATES=0 ;;
	--no-autostart) AUTOSTART=0 ;;
	--update) UPDATE=1 DEPS=0 ;;
	-h | --help)
		sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//'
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
have() { command -v "$1" >/dev/null 2>&1; }

# The program: given by the AppImage, next to this script (download), or a source build.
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

# ---- packages: the sound tools (parec, pactl), GStreamer with PipeWire (Screen glow on
# Wayland), and DKMS with this kernel's headers (Pulse's driver)
KERNEL=$(uname -r)
ACER=0
grep -qi acer /sys/class/dmi/id/sys_vendor 2>/dev/null && ACER=1
[ "$ACER" -eq 1 ] || DRV=0
# an update keeps a driver that is there and adds none
if [ "$UPDATE" -eq 1 ] && [ ! -e /etc/modules-load.d/pulse-acer.conf ]; then DRV=0; fi
packages() {
	if [ -e /run/ostree-booted ]; then
		echo "This system installs packages its own way (rpm-ostree): see docs/linux.md, \"What each part needs\"."
	elif have apt-get; then
		apt-get install -y -q curl pulseaudio-utils gstreamer1.0-tools gstreamer1.0-plugins-base gstreamer1.0-pipewire || true
		if [ "$DRV" -eq 1 ]; then
			apt-get install -y -q dkms "linux-headers-$KERNEL" || true
			# and the headers that come with each kernel update
			for p in $(dpkg-query -W -f '${Package}\n' 'linux-image-generic*' linux-image-amd64 2>/dev/null); do
				apt-get install -y -q "linux-headers-${p#linux-image-}" || true
			done
		fi
	elif have dnf; then
		dnf install -y -q curl pulseaudio-utils gstreamer1 gstreamer1-plugins-base pipewire-gstreamer || true
		[ "$DRV" -eq 0 ] || dnf install -y -q dkms "kernel-devel-$KERNEL" || true
	elif have pacman; then
		pacman -S --needed --noconfirm curl libpulse gstreamer gst-plugins-base gst-plugin-pipewire || true
		if [ "$DRV" -eq 1 ]; then
			base=$(cat "/usr/lib/modules/$KERNEL/pkgbase" 2>/dev/null || echo linux)
			pacman -S --needed --noconfirm dkms "$base-headers" || true
		fi
	elif have zypper; then
		zypper -n -q install curl pulseaudio-utils gstreamer gstreamer-plugins-base gstreamer-plugin-pipewire || true
		[ "$DRV" -eq 0 ] || zypper -n -q install dkms kernel-default-devel || true
	else
		echo "Unknown package manager: see docs/linux.md, \"What each part needs\"."
	fi
}
[ "$DEPS" -eq 0 ] || packages

# ---- permissions: the udev rule, its helper, the group
install -Dm755 "$HERE/pulse-acer-perms" "$LIB/pulse-acer-perms"
install -Dm644 "$HERE/60-pulse-acer.rules" /etc/udev/rules.d/60-pulse-acer.rules
getent group "$GROUP" >/dev/null || groupadd --system "$GROUP"
WHO=${SUDO_USER:-}
JOINED=0
if [ "$UPDATE" -eq 1 ]; then
	: # the group was set up when Pulse was installed
elif [ -n "$WHO" ] && [ "$WHO" != root ]; then
	if ! id -nG "$WHO" | tr ' ' '\n' | grep -qx "$GROUP"; then
		usermod -aG "$GROUP" "$WHO"
		JOINED=1
		echo "Added $WHO to the $GROUP group."
	fi
else
	echo "Run this with sudo from your own account, so it can add you to the $GROUP group;"
	echo "or add yourself: sudo usermod -aG $GROUP <your user name>"
fi
# names for the NitroSense key and the keyboard light keys
install -Dm644 "$HERE/61-pulse-acer.hwdb" /etc/udev/hwdb.d/61-pulse-acer.hwdb
systemd-hwdb update 2>/dev/null || udevadm hwdb --update 2>/dev/null || true
udevadm control --reload 2>/dev/null || true
udevadm trigger --subsystem-match=input --action=change 2>/dev/null || true

# ---- Pulse's driver: fans, sensors and keyboard lighting exactly as on Windows
driver() {
	src=/usr/src/pulse-acer-$DRIVER
	if ! have dkms; then
		echo "Pulse's driver isn't installed: DKMS is missing (docs/linux.md, \"Pulse's driver\")."
		return
	fi
	if ! dkms status -m pulse-acer -v "$DRIVER" -k "$KERNEL" 2>/dev/null | grep -q installed; then
		for old in /usr/src/pulse-acer-*; do
			[ -d "$old" ] || continue
			dkms remove -m pulse-acer -v "${old##*-}" --all >/dev/null 2>&1 || true
			rm -rf "$old"
		done
		mkdir -p "$src"
		cp "$HERE/driver/pulse_acer.c" "$HERE/driver/Makefile" "$HERE/driver/dkms.conf" "$src/"
		if ! { dkms add -m pulse-acer -v "$DRIVER" && dkms install -m pulse-acer -v "$DRIVER" -k "$KERNEL"; } >"$LIB/driver.log" 2>&1; then
			echo "Pulse's driver didn't build for kernel $KERNEL (log: $LIB/driver.log)."
			echo "Pulse still works with what the kernel offers by itself."
			return
		fi
		# an older one steps aside (while Pulse runs it can't: then from the next start)
		modprobe -r pulse_acer 2>/dev/null || true
	fi
	echo pulse_acer >/etc/modules-load.d/pulse-acer.conf
	if err=$(modprobe pulse_acer 2>&1); then
		return
	fi
	echo "Pulse's driver is built but didn't load: $err"
	if have mokutil && mokutil --sb-state 2>/dev/null | grep -q enabled; then
		echo "Secure Boot is on, so the laptop has to be told to trust it once:"
		for k in /var/lib/shim-signed/mok/MOK.der /var/lib/dkms/mok.pub; do
			[ -e "$k" ] || continue
			echo "    sudo mokutil --import $k     (choose a password, restart, pick \"Enroll MOK\")"
			break
		done
	fi
}
install -d -m2775 -g "$GROUP" "$STATE"
if [ "$DRV" -eq 1 ]; then driver; fi
"$LIB/pulse-acer-perms"
udevadm trigger --sysname-match='acer-gkbbl*' --sysname-match='pulse-acer' 2>/dev/null || true
udevadm trigger --subsystem-match=hidraw 2>/dev/null || true

# ---- Pulse itself: program, menu entry, icons, services
if [ "$PERMS_ONLY" -eq 0 ]; then
	# a new file under the old name, so a running Pulse keeps going and then starts the new one
	install -Dm755 "$BIN" "$PREFIX/bin/.pulse.new"
	mv -f "$PREFIX/bin/.pulse.new" "$PREFIX/bin/pulse"
	[ ! -f "$HERE/VERSION" ] || install -Dm644 "$HERE/VERSION" "$LIB/version"
	install -Dm755 "$HERE/uninstall.sh" "$LIB/uninstall.sh"
	install -Dm644 "$HERE/pulse-acer.desktop" "$PREFIX/share/applications/pulse-acer.desktop"
	for d in "$HERE"/icons/hicolor/*/apps; do
		size=$(basename "$(dirname "$d")")
		install -Dm644 "$d/pulse-acer.png" "$PREFIX/share/icons/hicolor/$size/apps/pulse-acer.png"
	done
	for f in metadata.json extension.js; do
		install -Dm644 "$HERE/gnome/$f" "$PREFIX/share/gnome-shell/extensions/pulse-acer@akspro2006.github.io/$f"
	done
	install -Dm644 "$HERE/pulse-acer.service" "$PREFIX/lib/systemd/user/pulse-acer.service"
	have gtk-update-icon-cache && gtk-update-icon-cache -q -t "$PREFIX/share/icons/hicolor" 2>/dev/null || true
	have update-desktop-database && update-desktop-database -q "$PREFIX/share/applications" 2>/dev/null || true
	if [ -d /run/systemd/system ]; then
		# the Super-key lock needs a stand-in keyboard
		echo uinput >/etc/modules-load.d/pulse-acer-keys.conf
		modprobe uinput 2>/dev/null || true
		install -Dm644 "$HERE/pulse-acer-keys.service" "$UNITS/pulse-acer-keys.service"
		# the graphics clocks need root: a small service sets them when Pulse asks
		for u in service path; do
			install -Dm644 "$HERE/pulse-acer-gpu.$u" "$UNITS/pulse-acer-gpu.$u"
		done
		# updates only for a downloaded release: a build of your own has no version to compare
		if [ "$UPDATES" -eq 1 ] && [ -f "$HERE/VERSION" ]; then
			install -Dm755 "$HERE/pulse-acer-update" "$LIB/pulse-acer-update"
			for u in service timer path; do
				install -Dm644 "$HERE/pulse-acer-update.$u" "$UNITS/pulse-acer-update.$u"
			done
		fi
		systemctl daemon-reload || true
		systemctl enable -q pulse-acer-keys.service || true
		systemctl restart pulse-acer-keys.service || true
		systemctl enable -q --now pulse-acer-gpu.path || true
		if [ -f "$UNITS/pulse-acer-update.timer" ]; then
			systemctl enable -q --now pulse-acer-update.timer pulse-acer-update.path || true
		fi
	else
		echo "No systemd here: Pulse's shortcuts, Typing effect, key lock and auto-update need it."
	fi
fi
[ "$UPDATE" -eq 0 ] || exit 0

# ---- Pulse starts at sign-in, as on Windows. Only the first time: later Pulse's own switch
# (Settings, "Start at sign-in") decides. src/sys/linux.rs writes the same entry.
if [ "$PERMS_ONLY" -eq 0 ] && [ -n "$WHO" ] && [ "$WHO" != root ]; then
	su "$WHO" -s /bin/sh -c '
		c=${XDG_CONFIG_HOME:-$HOME/.config}
		f=$c/autostart/pulse-acer.desktop
		[ ! -e "$c/pulse-acer/settings.json" ] && [ ! -e "$f" ] || exit 0
		mkdir -p "$c/autostart" && cat >"$f"
		[ "$1" -eq 1 ] || echo "Hidden=true" >>"$f"' sh "$AUTOSTART" <<-'EOS' || true
		[Desktop Entry]
		Type=Application
		Name=Pulse
		Comment=Fans, power modes and keyboard lighting
		Exec="/usr/local/bin/pulse" --tray
		Icon=pulse-acer
		Terminal=false
		X-GNOME-Autostart-enabled=true
	EOS
fi

echo
if [ "$PERMS_ONLY" -eq 0 ]; then
	echo "Pulse is installed: open \"Pulse\" from your app menu."
	[ "$AUTOSTART" -eq 0 ] || echo "  - It starts by itself when you sign in; its Settings can switch that off."
else
	echo "Pulse's permissions are installed. Pulse itself stays where it is."
fi
[ "$JOINED" -eq 0 ] || echo "  - Restart the laptop once: some parts only let Pulse in after that."
[ "$ACER" -eq 1 ] || echo "  - This doesn't look like an Acer laptop, so the fans and keyboard can't be controlled."
if [ -f "$UNITS/pulse-acer-update.timer" ]; then
	echo "  - It updates itself once a day; switch that off in Pulse's settings."
fi
echo "  - To remove it again: ${PULSE_UNINSTALL_HINT:-sudo $LIB/uninstall.sh}"

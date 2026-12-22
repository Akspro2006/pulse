#!/bin/sh
# Installs Pulse on Linux, or updates it:
#   curl -fsSL https://raw.githubusercontent.com/Akspro2006/pulse/main/install.sh | sh
# Downloads the latest release, checks it against its published checksum, and runs its own
# installer (packaging/linux/install.sh) with sudo. Options are passed on: ... | sh -s -- --help
set -eu
main() {
	REPO=https://github.com/Akspro2006/pulse
	FILE=pulse-linux-x86_64.tar.gz
	base=${PULSE_DOWNLOAD:-$REPO/releases/latest/download}
	say() { printf '%s\n' "$*"; }
	fail() {
		say "Pulse: $*" >&2
		exit 1
	}
	[ "$(uname -s)" = Linux ] || fail "this installs the Linux version. For Windows: $REPO/releases/latest"
	[ "$(uname -m)" = x86_64 ] || fail "there is only a build for 64-bit Intel and AMD processors (this is $(uname -m))."
	for t in curl tar sha256sum; do
		command -v "$t" >/dev/null || fail "please install $t first."
	done
	if [ "$(id -u)" -eq 0 ]; then
		sudo=
	else
		command -v sudo >/dev/null || fail "sudo is needed (or run this as root)."
		sudo=sudo
	fi
	tmp=$(mktemp -d)
	trap 'rm -rf "$tmp"' EXIT
	say "Downloading Pulse..."
	curl -fL --progress-bar -o "$tmp/$FILE" "$base/$FILE" || fail "the download didn't work."
	curl -fsSL -o "$tmp/$FILE.sha256" "$base/$FILE.sha256" || fail "the latest release has no checksum for its Linux build, so nothing was installed."
	sum=$(cut -d' ' -f1 "$tmp/$FILE.sha256")
	(cd "$tmp" && echo "$sum  $FILE" | sha256sum -c - >/dev/null 2>&1) || fail "the download doesn't match its checksum; nothing was installed."
	tar -xzf "$tmp/$FILE" -C "$tmp"
	say "Installing (sudo may ask for your password)..."
	$sudo sh "$tmp/pulse-linux-x86_64/install.sh" "$@"
}
# all in one function, so a download of this script that breaks off runs nothing
main "$@"

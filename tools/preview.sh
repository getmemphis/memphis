#!/usr/bin/env bash
# Draws a program with made-up data in every theme, as one picture.
#   tools/preview.sh launcher [state] [--watch]
# Wine has no Segoe UI, so text is a bit off. Check the final look in the VM.
set -euo pipefail
cd "$(dirname "$0")/.."

watch=
names=()
for argument; do
	case $argument in
	--watch) watch=1 ;;
	*) names+=("$argument") ;;
	esac
done
program=${names[0]:-}
if [[ -z $program || ! -e crates/$program/examples/preview.rs ]]; then
	echo "usage: tools/preview.sh PROGRAM [state] [--watch]" >&2
	echo "programs: $(cd crates && echo */examples/preview.rs | sed 's#/examples/preview.rs##g')" >&2
	exit 1
fi

out=target/preview
target=x86_64-pc-windows-gnu
mkdir -p "$out"

# Never opens windows on the desktop, never touches the normal wine prefix.
unset DISPLAY WAYLAND_DISPLAY
export WINEPREFIX=$PWD/$out/prefix WINEDEBUG=-all WINEDLLOVERRIDES="mscoree,mshtml="
if [[ ! -e $out/ready ]]; then
	echo "setting up wine, only the first time"
	wineboot -i >/dev/null 2>&1
	wine reg add 'HKCU\Software\Wine\Drivers' /v Graphics /d null /f >/dev/null 2>&1
	touch "$out/ready"
fi

draw() {
	cargo build -q -p "memphis-$program" --example preview --target "$target" || return
	wine "target/$target/debug/examples/preview.exe" "$out/new.bmp" "${names[1]:-}" || return
	# Moved in one go, so an open viewer never reads half a picture.
	magick "$out/new.bmp" -define png:compression-level=1 "$out/new.png" || return
	mv "$out/new.png" "$out/$program.png"
	rm "$out/new.bmp"
	echo "$out/$program.png"
}

if [[ -z $watch ]]; then
	draw
	exit
fi
echo "drawing again on every save, Ctrl+C to stop"
while true; do
	touch "$out/drawn"
	draw || true
	until [[ -n $(find crates assets -type f -newer "$out/drawn" -print -quit) ]]; do
		sleep 0.3
	done
done

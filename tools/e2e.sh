#!/usr/bin/env bash
# Runs real updates under wine, against a local copy of the release layout.
set -euo pipefail
cd "$(dirname "$0")/.."

work=$(mktemp -d)
site=$work/site
app="$work/my apps/chloë/memphis"
server=
stub=

# Never opens windows on the desktop, never touches the normal wine prefix.
unset DISPLAY WAYLAND_DISPLAY
export WINEPREFIX=$work/prefix WINEDEBUG=-all WINEDLLOVERRIDES="mscoree,mshtml="

cleanup() {
	wineserver -k 2>/dev/null || true
	[[ -z $server ]] || kill "$server" 2>/dev/null || true
	wineserver -w 2>/dev/null || true
	rm -rf "$work"
}
trap cleanup EXIT

fail() {
	echo "FAILED: $1" >&2
	cat "$work/taskkill.log" >&2 2>/dev/null || true
	for f in current next previous bad update.log; do
		[[ ! -e $app/$f ]] || echo "  $f: $(tr '\n' ' ' <"$app/$f")" >&2
	done
	exit 1
}

state() { cat "$app/$1" 2>/dev/null || true; }

wait_until() {
	local what=$1
	shift
	for _ in $(seq 150); do
		if "$@"; then return; fi
		sleep 0.2
	done
	fail "timed out waiting until $what"
}

is() { [[ $(state "$1") == "$2" ]]; }
has() { state "$1" | grep -q "$2"; }
windows() { wine tasklist 2>/dev/null | grep -c memphis-wm.exe || true; }
window_open() { [[ $(windows) -ge 1 ]]; }

start() {
	rm -f "$app/update.log"
	wine "$app/memphis.exe" &
	stub=$!
}

# Fails until the process has a window to close.
close_window() { wine taskkill /im memphis-wm.exe >"$work/taskkill.log" 2>&1; }

# Closes the window politely and waits for memphis to end.
stop() {
	wait_until "the window closes" close_window
	wait "$stub" || fail "memphis ended with an error"
}

# publish <version> <key>
publish() {
	local out=$work/out-$1
	MEMPHIS_VERSION=$1 tools/package.sh "$out" >/dev/null
	minisign -S -W -s "$work/$2.key" -x "$out/manifest.minisig" -m "$out/manifest" >/dev/null
	mkdir -p "$site/download/v$1" "$site/latest/download"
	cp "$out"/* "$site/download/v$1/"
	cp "$out"/manifest* "$site/latest/download/"
}

mkdir -p "$site" "$app"
for key in good evil; do
	minisign -G -W -E -p "$work/$key.pub" -s "$work/$key.key" >/dev/null
done

python3 -u -m http.server --bind 127.0.0.1 --directory "$site" 0 >"$work/server.log" 2>&1 &
server=$!
port=
for _ in $(seq 50); do
	port=$(sed -n 's/.* port \([0-9]*\) .*/\1/p' "$work/server.log")
	[[ -z $port ]] || break
	sleep 0.1
done
[[ -n $port ]] || fail "test server didn't start"

export MEMPHIS_BASE_URL=http://127.0.0.1:$port MEMPHIS_PUBKEY
MEMPHIS_PUBKEY=$(tail -n1 "$work/good.pub")

wineboot -i >/dev/null 2>&1
wine reg add 'HKCU\Software\Wine\Drivers' /v Graphics /d null /f >/dev/null 2>&1

publish 0.1.0 good
bsdtar -xf "$work/out-0.1.0/memphis-0.1.0.zip" -C "$app"

publish 0.2.0 good
start
wait_until "0.2.0 is staged" is next 0.2.0
is current 0.1.0 || fail "0.2.0 was applied while running"
stop
start
wait_until "0.2.0 is current" is current 0.2.0
wait_until "the second check is done" has update.log "up to date"
stop
[[ -s $app/versions/0.2.0/memphis-launcher.exe ]] || fail "the launcher is missing"
[[ -s $app/versions/0.2.0/memphis-bar.exe ]] || fail "the bar is missing"
[[ -s $app/versions/0.2.0/memphis-quick.exe ]] || fail "quick settings are missing"
[[ -s $app/versions/0.2.0/memphis-wallpaper.exe ]] || fail "the wallpaper is missing"
echo "ok: updates on the next start"

launcher=$app/versions/0.2.0/memphis-launcher.exe
mv "$launcher" "$work/launcher"
start
wait_until "the window opens" window_open
wait_until "the check is done" has update.log "up to date"
stop
is current 0.2.0 && [[ -z $(state bad) ]] || fail "0.2.0 counts as broken"
mv "$work/launcher" "$launcher"
echo "ok: works without the launcher"

MEMPHIS_TEST_CRASH=1 publish 0.3.0 good
updater=$app/versions/0.2.0/memphis-update.exe
mv "$updater" "$work/updater"
start
wait_until "0.3.0 is staged" is next 0.3.0
stop
mv "$work/updater" "$updater"
echo "ok: the previous updater covers for a missing one"

start
wait_until "0.3.0 is marked bad" has bad 0.3.0
wait_until "0.2.0 is back" is current 0.2.0
stop
echo "ok: a crashing version is rolled back"

mv "$updater" "$work/updater"
start
wait_until "the missing updater is logged" has update.log "can't start"
stop
mv "$work/updater" "$updater"
echo "ok: a missing updater is logged"

publish 0.4.0 good
start
wait_until "0.4.0 is staged" is next 0.4.0
[[ -s $app/versions/0.4.0/memphis-settings.exe ]] || fail "settings are missing from the update"
stop
rm "$app/versions/0.4.0/memphis-wm.exe"
start
wait_until "0.4.0 is marked bad" has bad 0.4.0
wait_until "0.2.0 is back" is current 0.2.0
stop
echo "ok: a version with a missing exe is rolled back"

publish 0.5.0 evil
start
wait_until "the signature is refused" has update.log signature
stop
[[ ! -e $app/next && ! -e $app/versions/0.5.0 ]] || fail "0.5.0 was staged"
echo "ok: a release signed with another key is refused"

kill "$server"
wait "$server" 2>/dev/null || true
server=
start
wait_until "the check reports offline" has update.log offline
stop
echo "ok: works offline"

start
wait_until "the window opens" window_open
wine "$app/memphis.exe" || fail "second start ended with an error"
[[ $(windows) == 1 ]] || fail "$(windows) windows after starting twice"
stop
echo "ok: starting twice opens one window"

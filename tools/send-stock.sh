#!/bin/sh
# Copies one built app to a Brick on stock firmware over SSH:
#   tools/send-stock.sh 192.168.2.112 dist/stock/Apps/SightTrainer
# Adds or updates that folder in Apps on the SD card, touches nothing else there, and checks
# every file after copying. Asks for the Brick's password once unless a key is set up.
#
# Do not run it while the card is also open on a computer over USB: that damages the card's index.
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"

usage() {
    echo "usage: tools/send-stock.sh <address of the Brick> <app folder>" >&2
    echo "built apps:" >&2
    for d in "$ROOT"/dist/stock/Apps/*/; do
        if [ -d "$d" ]; then echo "  dist/stock/Apps/$(basename "$d")" >&2; else echo "  none, run tools/build-stock.sh" >&2; fi
    done
    exit 2
}
[ $# -eq 2 ] || usage
HOST="$1"
[ -d "$2" ] || { echo "No such folder: $2" >&2; usage; }
APP="$(cd "$2" && pwd)"
NAME="$(basename "$APP")"
for f in launch.sh config.json; do
    [ -f "$APP/$f" ] || { echo "Not an app folder, it has no $f: $2" >&2; usage; }
done
# the name becomes part of a command on the Brick
case "$NAME" in
-* | *[!A-Za-z0-9._-]*) echo "Use only letters, digits, . _ - in the folder name: $NAME" >&2; exit 2 ;;
esac

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
sums() { sed 's/  */ /' | sort -k 2; }
(cd "$APP/.." && find "$NAME" -type f ! -name .DS_Store -exec md5 -r {} +) | sums >"$WORK/here"

echo "Sending $NAME to $HOST"
# COPYFILE_DISABLE keeps macOS from adding ._ files
COPYFILE_DISABLE=1 tar --no-xattrs --exclude .DS_Store -C "$APP/.." -cf - "$NAME" | ssh "root@$HOST" '
    grep -q " /mnt/SDCARD " /proc/mounts || { echo "No SD card at /mnt/SDCARD" >&2; exit 1; }
    mkdir -p /mnt/SDCARD/Apps && cd /mnt/SDCARD/Apps || exit 1
    tar -xof - || exit 1
    sync
    find '"$NAME"' -type f -exec md5sum {} \;' >"$WORK/there.raw" || { echo "Sending failed" >&2; exit 1; }
sums <"$WORK/there.raw" >"$WORK/there"

# files that are only on the Brick (from an older version) are fine
if comm -23 "$WORK/here" "$WORK/there" | grep .; then
    echo "These files did not arrive correctly. Send again." >&2
    exit 1
fi
echo "Done: $(wc -l <"$WORK/here" | tr -d ' ') files in Apps/$NAME, all checked"

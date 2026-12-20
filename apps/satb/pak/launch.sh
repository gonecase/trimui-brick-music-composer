#!/bin/sh
# NextUI pak entry point: Tools/tg5040/SATB.pak/launch.sh
PAK_DIR="$(dirname "$0")"
PAK_NAME="$(basename "$PAK_DIR" .pak)"
cd "$PAK_DIR" || exit 1
exec >"$LOGS_PATH/$PAK_NAME.txt" 2>&1
set -x
export MZ_DATA="$SDCARD_PATH/Minizart"
mkdir -p "$MZ_DATA"
sh "$SYSTEM_PATH/bin/governor.sh" powersave 2>/dev/null
./satb

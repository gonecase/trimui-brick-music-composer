#!/bin/sh
# Launcher for the stock TrimUI menu (Apps/Metronome on the SD card).
APP_DIR="$(cd "$(dirname "$0")" && pwd)"

# Settings, saved setups, recordings and the log live outside the app folder, so replacing the app keeps them.
export MZ_DATA="/mnt/SDCARD/Minizart"
mkdir -p "$MZ_DATA"
cd "$APP_DIR" || exit 1
exec >"$MZ_DATA/metronome-log.txt" 2>&1
echo "Metronome, $(date); firmware $(head -n1 /etc/version 2>/dev/null)"

# Tells the app that it runs on the handheld (NextUI sets this itself).
export PLATFORM=tg5040
# The device's own SDL2 is not on the default library path.
export LD_LIBRARY_PATH="/usr/trimui/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"

# The stock system sleeps without these while an app only plays sound.
restore() { rm -f /tmp/stay_awake /tmp/stay_alive; }
trap restore EXIT INT TERM HUP
echo 1 >/tmp/stay_awake
echo 1 >/tmp/stay_alive

chmod +x ./metronome 2>/dev/null
./metronome
echo "exit code: $?"
sync

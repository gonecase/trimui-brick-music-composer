#!/bin/sh
# Builds the apps for the TrimUI Brick, for the stock firmware:
#   tools/build-stock.sh          all apps
#   tools/build-stock.sh satb     dist/stock/Apps/SATB          and dist/SATB-stock.zip
#   tools/build-stock.sh sight    dist/stock/Apps/SightTrainer  and dist/SightTrainer-stock.zip
#   tools/build-stock.sh metronome  dist/stock/Apps/Metronome  and dist/Metronome-stock.zip
# Copy the folder to Apps on the SD card, or unzip at the top of the card.
set -eu
cd "$(dirname "$0")/.."
IMAGE=brick-minizart-build
APPS="${*:-satb sight metronome}"
for app in $APPS; do
    case "$app" in satb | sight | metronome) ;; *) echo "unknown app: $app" >&2; exit 2 ;; esac
done

BUILD="$(date "+%d %b %Y %H:%M")"

docker build --platform linux/arm64 -t "$IMAGE" tools/docker
docker run --rm --platform linux/arm64 \
    -v "$PWD":/work -w /work \
    -v brick-minizart-cargo:/opt/cargo/registry \
    -e SATB_BUILD="$BUILD" -e SIGHT_BUILD="$BUILD" -e METRONOME_BUILD="$BUILD" -e APPS="$APPS" \
    -e CARGO_TARGET_DIR=/work/target/brick \
    "$IMAGE" sh -ec '
        for app in $APPS; do
            cargo build --release --locked -p "$app" --target aarch64-unknown-linux-gnu
            "${CROSS_COMPILE}strip" -o "target/brick/$app" "target/brick/aarch64-unknown-linux-gnu/release/$app"
        done'

for app in $APPS; do
    case "$app" in
    satb) NAME=SATB FILES=packaging/stock ;;
    sight) NAME=SightTrainer FILES=packaging/sight ;;
    metronome) NAME=Metronome FILES=packaging/metronome ;;
    esac
    DIR="dist/stock/Apps/$NAME"
    rm -rf "$DIR" "dist/$NAME-stock.zip"
    mkdir -p "$DIR"
    cp "$FILES/config.json" "$FILES/icon.png" "$FILES/launch.sh" "target/brick/$app" "$DIR/"
    cp assets/fonts/AtkinsonHyperlegible-OFL.txt assets/fonts/Bravura-LICENSE.txt "$DIR/"
    # the metronome plays no guitar
    [ "$app" = metronome ] || cp assets/instruments/nylon.pack assets/instruments/nylon-guitar-credits.txt "$DIR/"
    # recordings of a tanpura and of a counting voice, if there are any
    if [ "$app" = metronome ] && [ -d assets/metronome ]; then cp -R assets/metronome "$DIR/sounds"; fi
    chmod 755 "$DIR/launch.sh" "$DIR/$app"
    (cd dist/stock && zip -qrX "../$NAME-stock.zip" "Apps/$NAME")
    unzip -l "dist/$NAME-stock.zip"
done
echo "Version in the menu: built $BUILD"

#!/bin/sh
# Makes a computer voice that counts ("1 e & a") for the metronome, with the voices of this Mac:
#   tools/voice-computer.sh [voice] [words per minute]
# It is a stand-in for real recordings (docs/recording-voice.md), which always go before it. Apple allows
# its voices for personal use only, so the files are not in git: do not publish them or a build with them.
set -eu
cd "$(dirname "$0")/.."
VOICE="${1:-Samantha}" RATE="${2:-260}"
DIR=assets/metronome/voice-computer
mkdir -p "$DIR"
# a word, and how to write it so that it is said right
while read -r word spoken; do
    say -v "$VOICE" -r "$RATE" -o "$DIR/$word.wav" --data-format=LEI16@48000 "$spoken"
done <<WORDS
one one
two two
three three
four four
five five
six six
seven seven
eight eight
nine nine
ten ten
eleven eleven
twelve twelve
thirteen thirteen
fourteen fourteen
fifteen fifteen
sixteen sixteen
e ee
and and
a uh
trip trip
let let
WORDS
echo "$(ls "$DIR" | wc -l | tr -d ' ') words by $VOICE in $DIR"

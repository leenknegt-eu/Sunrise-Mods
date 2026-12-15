#!/usr/bin/env bash
# Runs Sunrise-Mods ports in a real Sunrise client, on a private display, for sunrise-ctl to drive.
#
# usage: tools/run-in-client.sh WORLD PORT_DIR...    build Create + the ports, open WORLD (new)
#        tools/run-in-client.sh ctl ARGS...          sunrise-ctl against the running client
#
#   CREATE_DIR=/path/to/create-sunrise/create   Create to build with (needs create::api, so main)
#   KEEP_WORLD=1   reopen WORLD instead of making it afresh
#   NO_BUILD=1     start the last build again (to reopen a world after quitting)
#   For a Farmer's Delight addon, pass its base too:
#   tools/run-in-client.sh WORLD farmersdelight-sunrise create-slice-and-dice
#
# It builds Create and the ports into the launcher profile `ports` (`sunrise-launcher native-build`),
# then starts that native image's own client on Xvfb display :78 with a control socket, in
# creative. Then, for example:
#   tools/run-in-client.sh ctl command "setblock 0 70 0 create:creative_motor[facing=east]"
#   tools/run-in-client.sh ctl command "data get block 1 70 0"      # speeds, block entity data
#   tools/run-in-client.sh ctl screenshot /tmp/shot.png
#   tools/run-in-client.sh ctl quit
# The game log is in the profile's logs/latest.log; the client's output in $RUN/client.log.
#
# Needs, once: the launcher (`sunrise-launcher`), signed in, with the pinned Dev build installed and
# prepared; then `sunrise-launcher instance create ports` and
# `sunrise-launcher switch dev-2026-12-02-814d486 --profile ports`. Each port's [[jar]] (and
# Create's) must be in the profile's jars/ as <sha512>.jar. Set `pauseOnLostFocus:false` in its
# options.txt is done for you; chatVisibility 2 (`ctl options-set chatVisibility 2`) keeps chat
# out of screenshots.
#
# Why not `sunrise-launcher play`: on launcher 1.4.1 it starts the plain base build, not the native
# image `native-build` pins to the profile (create-api-probes/run-local.sh, the same approach).
#
# Things only a client shows (2026-12-09): a block JSON declaring its template's property and a
# part attached twice stop the game loading; goggles ask a part on the client with only the data
# the client was sent; Create draws an `acts_as` block with its blockstate's model.
set -euo pipefail

BASE=${BASE:-dev-2026-12-02-814d486}
PROFILE_NAME=${PROFILE_NAME:-ports}
DISPLAY_NUM=${DISPLAY_NUM:-:78}
DATA=$HOME/.local/share/sunrise
PROFILE=$DATA/game/instances/$PROFILE_NAME
WORK=${WORK:-${XDG_CACHE_HOME:-$HOME/.cache}/sunrise-mods/client-build}
# A Unix socket's path holds at most 107 bytes, so the run folder stays short.
RUN=${RUN:-$HOME/.sunrise-mods-run}
SOCK=$RUN/ctl.sock

image() {
    python3 -I -c '
import json, sys
print(json.load(open(sys.argv[1]))["instances"][sys.argv[2]]["version"])' \
        "$DATA/launcher/instances.json" "$PROFILE_NAME"
}

if [[ ${1:-} == ctl ]]; then
    shift
    exec "$DATA/launcher/versions/$(image)/sunrise-ctl" --socket "$SOCK" "$@"
fi

WORLD=${1:?usage: run-in-client.sh WORLD PORT_DIR... | ctl ARGS...}
shift
mkdir -p "$RUN"

if [[ ${NO_BUILD:-0} != 1 ]]; then
    CREATE_DIR=$(realpath "${CREATE_DIR:?set CREATE_DIR to the create folder of a create-sunrise checkout}")
    echo "== Copying $CREATE_DIR and $* into $WORK"
    rm -rf "$WORK" && mkdir -p "$WORK/create"
    tar cf - --exclude=./target --exclude=./.sunrise --exclude=./src/engine/target -C "$CREATE_DIR" . \
        | tar xf - -C "$WORK/create"
    for p in "$@"; do
        p=$(realpath "$p")
        mkdir -p "$WORK/$(basename "$p")"
        tar cf - --exclude=./target --exclude=./.sunrise -C "$p" . | tar xf - -C "$WORK/$(basename "$p")"
    done
    echo "== Building into the $PROFILE_NAME profile (a few minutes)"
    sunrise-launcher native-build "$WORK" --instance "$PROFILE_NAME" --version "$BASE" --trust-native-code </dev/null \
        | grep -v "built field by field" | tail -4
fi
NATIVE=$DATA/launcher/versions/$(image)
[[ -x $NATIVE/sunrise-client ]] || { echo "no client in $NATIVE" >&2; exit 1; }

if ! DISPLAY=$DISPLAY_NUM xdpyinfo >/dev/null 2>&1; then
    setsid Xvfb "$DISPLAY_NUM" -screen 0 1280x720x24 -nolisten tcp >"$RUN/xvfb.log" 2>&1 </dev/null &
    until DISPLAY=$DISPLAY_NUM xdpyinfo >/dev/null 2>&1; do sleep 0.3; done
fi
[[ -f "$PROFILE/options.txt" ]] && sed -i 's/^pauseOnLostFocus:true/pauseOnLostFocus:false/' "$PROFILE/options.txt"

RESOURCES=$(ls -d "$DATA/launcher/versions/$BASE"/.local/launcher-prepared/*/resources | head -1)
rm -f "$SOCK"
[[ ${KEEP_WORLD:-0} == 1 ]] || rm -rf "${PROFILE:?}/saves/$WORLD"
echo "== Starting the client: world $WORLD, display $DISPLAY_NUM"
# All of the subshell's output goes to the log, so a caller piping this script isn't held open.
(cd "$PROFILE" && DISPLAY=$DISPLAY_NUM SUNRISE_HOME=$PROFILE exec setsid "$NATIVE/sunrise-client" \
    --resources "$RESOURCES" --game-dir "$PROFILE" --home "$PROFILE" --world "$WORLD" --creative \
    --control --control-socket "$SOCK") >"$RUN/client.log" 2>&1 </dev/null &
for _ in $(seq 1 120); do [[ -S "$SOCK" ]] && break; sleep 1; done
if ! "$NATIVE/sunrise-ctl" --socket "$SOCK" --timeout 300 wait-ready >/dev/null; then
    echo "The client didn't come up; its last lines:" >&2
    tail -5 "$RUN/client.log" >&2
    exit 1
fi
echo "== Ready. Game log: $PROFILE/logs/latest.log"

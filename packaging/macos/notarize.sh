#!/bin/bash
# Send a signed .dmg to Apple to be checked (notarised), wait for the answer, and attach it
# to the .dmg, so macOS opens Oreyard without asking even when the Mac is offline.
#
#   packaging/macos/notarize.sh dist/Oreyard-0.1.0-macOS.dmg
#
# Needs APPLE_ID, APPLE_TEAM_ID and APPLE_APP_PASSWORD (an app-specific password made at
# account.apple.com) in the environment, and a .dmg made by app.sh with
# MACOS_SIGNING_IDENTITY set: Apple refuses anything without a Developer ID signature.
set -euo pipefail
dmg=$1
: "${APPLE_ID:?}" "${APPLE_TEAM_ID:?}" "${APPLE_APP_PASSWORD:?}"

who=(--apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" --password "$APPLE_APP_PASSWORD")
# It may end with an error when Apple refuses: read its answer either way.
answer=$(xcrun notarytool submit "$dmg" "${who[@]}" --wait --timeout 1h --output-format json) || true
echo "$answer"
id=$(plutil -extract id raw -o - - <<<"$answer")
status=$(plutil -extract status raw -o - - <<<"$answer")
if [ "$status" != Accepted ]; then
    echo "Apple said: $status. What it found:"
    xcrun notarytool log "$id" "${who[@]}" || true
    exit 1
fi
xcrun stapler staple "$dmg"
xcrun stapler validate "$dmg"
# What a downloaded copy will meet: Gatekeeper has to accept it.
spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"

#!/bin/sh
# Use Wear Services' own selection rather than changing wallpaper roles.
set -eu
export ANDROID_SERIAL=${1:?watch IP:port or serial}
action=com.google.android.wearable.app.DEBUG_SURFACE
current() {
    adb shell am broadcast -a "$action" --es operation current-watchfaceid
}
case ${2:-status} in
    status) current; exit 0 ;;
    select) face=dev.watch8.wrist ;;
    daily) face=dev.watch8.daily
        adb shell dumpsys package dev.watch8.surface | grep -q 'dev.watch8.surface/.StepCard' || {
            echo 'Install the step provider first.' >&2; exit 1;
        } ;;
    hybrid) face=dev.watch8.hybrid
        adb shell dumpsys package dev.watch8.surface | grep -q 'dev.watch8.surface/.PulseCard' || {
            echo 'Install the native pulse provider first.' >&2; exit 1;
        } ;;
    *) echo 'Expected status, select, hybrid or daily' >&2; exit 2 ;;
esac
adb shell pm path "$face" | grep '^package:'
before=$(current)
printf '%s\n' "$before"
case $before in
    *"Current watch face id=[$face]"*) exit 0 ;;
    *'Current watch face id=['*) ;;
    *) echo 'Unable to identify previous face' >&2; exit 1 ;;
esac
adb shell am broadcast -a "$action" --es operation set-watchface --es watchFaceId "$face"
for delay in 1 2 4; do
    sleep "$delay"
    if current | grep -F "Current watch face id=[$face]"; then exit 0; fi
done
echo 'Selection unconfirmed. Check the watch face picker.' >&2
exit 1

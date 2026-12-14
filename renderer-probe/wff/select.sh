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
    select) ;;
    *) echo 'Expected status or select' >&2; exit 2 ;;
esac
adb shell pm path dev.watch8.wrist | grep '^package:'
before=$(current)
printf '%s\n' "$before"
case $before in
    *'Current watch face id=[dev.watch8.wrist]'*) exit 0 ;;
    *'Current watch face id=['*) ;;
    *) echo 'Unable to identify previous face' >&2; exit 1 ;;
esac
adb shell am broadcast -a "$action" --es operation set-watchface --es watchFaceId dev.watch8.wrist
for delay in 1 2 4; do
    sleep "$delay"
    if current | grep -F 'Current watch face id=[dev.watch8.wrist]'; then exit 0; fi
done
echo 'Selection unconfirmed. Check the watch face picker.' >&2
exit 1

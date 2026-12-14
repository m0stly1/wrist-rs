#!/bin/sh
# SM-L335F, Android API 37. Use the same user and roles as this watch.
set -eu
export ANDROID_SERIAL=${1:?watch IP:port}
mode=${2:?both or split}
helper=${3:-"$(dirname "$0")/../build/wire/helper/helper-dex.jar"}
rust=dev.watch8.surface/dev.watch8.surface.RustClock
samsung=com.samsung.android.watch.watchface.infomodular/com.samsung.android.watch.watchface.infomodular.InfoModularWatchFaceService
test "$(adb shell getprop ro.product.model | tr -d '\r')" = SM-L335F
test "$(adb shell am get-current-user | tr -d '\r')" = 0
test "$(adb shell getprop ro.build.version.sdk | tr -d '\r')" = 37
case "$mode" in
 both) adb shell dumpsys package dev.watch8.surface | grep -Eq 'versionName=0\.11[[:space:]]*$' ;;
 split) adb shell pm path "${samsung%/*}" | grep '^package:' ;;
 *) exit 2 ;;
esac
adb push "$helper" /data/local/tmp/wrist-v11.jar
select_role(){
    adb shell "CLASSPATH=/data/local/tmp/wrist-v11.jar app_process /system/bin SetWallpaper $1 $2"
}
if [ "$mode" = both ]; then
    select_role "$rust" both
else
    select_role "$samsung" lock
    select_role "$rust" system
fi
sleep 1
adb shell dumpsys wallpaper | awk -v mode="$mode" -v rust="$rust" -v samsung="$samsung" '
/Fallback wallpaper state:/ {exit}
/mWhich=/ {which=$0;print}
/mWallpaperComponent=/ {
 print
 if (index($0,rust) && which~/mWhich=3:/) both++
 if (index($0,rust) && which~/mWhich=1:/) systemRole++
 if (index($0,samsung) && which~/mWhich=2:/) lockRole++
 count++
}
END {exit !(mode=="both" ? both==1 && count==1 : systemRole==1 && lockRole==1 && count==2)}'

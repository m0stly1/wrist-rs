#!/bin/sh
# Use one shell session. No meminfo dump, forced GC, tracing or settings changes.
set -eu
if [ "$#" -ne 3 ]; then
    echo "usage: $0 ADB_SERIAL SECONDS NEW_DIRECTORY" >&2
    exit 2
fi
case "$2" in ''|*[!0-9]*|0*) echo "expected positive integer seconds" >&2; exit 2;; esac
umask 077
mkdir "$3"
cd "$3"
adb -s "$1" shell -T "sh -s -- $2" > capture <<'REMOTE'
set -eu
pid=$(pidof system_server)
snapshot() {
    test "$(pidof system_server)" = "$pid"
    printf '===sched-%s\n' "$1"
    echo "$pid"
    date +%s
    read -r uptime < /proc/uptime
    echo "$uptime"
    for task in /proc/"$pid"/task/*; do
        if ! read -r name < "$task/comm" 2>/dev/null; then continue; fi
        case "$name" in
            HeapTaskDaemon|socket_writer_q|android.display|android.anim|android.anim.lf)
                echo "${task##*/}"
                echo "$name"
                read -r stat < "$task/schedstat"
                echo "$stat"
                ;;
        esac
    done
}
snapshot a
sleep "$1"
snapshot b
echo ===gc.log
logcat -b main -d --pid="$pid" -s system_server:I | grep ' GC freed ' || :
echo ===loops
dumpsys looper_stats | grep -E ',android\.(anim|display)' || :
echo ===done
REMOTE
awk '/^===/{if (file) close(file); file=substr($0,4); next}
     file ~ /^(sched-a|sched-b|gc.log|loops)$/ {print >file}
     END{if(file!="done")exit 1}' capture
test -s sched-a && test -s sched-b
rm capture

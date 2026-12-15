package dev.watch8.surface;

import android.content.SharedPreferences;
import static dev.watch8.surface.HeartRateService.*;

final class HealthStore {
    static synchronized int save(SharedPreferences store, long now, long newest, int bpm,
            long latest, int daily) {
        if(bpm==0 && daily<0)return 0;
        // Ask Android for offsets only for step batches.
        long previous = daily < 0 ? 0 : store.getLong("steps_at", 0);
        int minute = 0, oldOffset = 0, offset = 0;
        if (daily >= 0) {
            java.util.TimeZone zone = java.util.TimeZone.getDefault();
            minute = (int)Math.floorDiv(now + zone.getOffset(now), 60000L);
            oldOffset = previous > 0 ? zone.getOffset(previous) : 0;
            offset = zone.getOffset(latest);
        }
        int flags = changes(now, minute, bpm == 0 ? 0 : store.getLong("measured_at", 0),
            newest, bpm, previous, latest, daily < 0 ? -1 : store.getInt("steps", -1),
            daily, oldOffset, offset);
        if(flags==0)return 0;
        SharedPreferences.Editor edit=store.edit();
        if((flags&2)!=0)edit.putInt("steps",daily).putLong("steps_at",latest);
        if ((flags&1)!=0) {
            edit.putInt("bpm", bpm).putLong("measured_at", newest);
        }
        // One notification for both streams, including when a new sample repeats the same BPM.
        edit.putInt(REVISION, store.getInt(REVISION, 0) + 1).apply();
        return flags;
    }
}

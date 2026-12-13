package dev.watch8.surface;

import android.content.Context;
import android.content.SharedPreferences;
import android.os.SystemClock;
import android.util.Log;
import androidx.health.services.client.HealthServices;
import androidx.health.services.client.PassiveListenerService;
import androidx.health.services.client.data.DataPointContainer;
import androidx.health.services.client.data.DataType;
import androidx.health.services.client.data.PassiveListenerConfig;
import androidx.health.services.client.data.SampleDataPoint;
import com.google.common.util.concurrent.ListenableFuture;
import java.util.Collections;
import java.util.concurrent.Executor;

public final class HeartRateService extends PassiveListenerService {
    static { System.loadLibrary("rustclock"); }
    private static native int changes(long now, long midnight, long oldPulse, long pulse,
        int bpm, long oldStepTime, long stepTime, int oldSteps, int steps);
    static final String STORE = "heart_rate";
    static final String TAG = "RustClockHealth";
    static void register(final Context context) {
        register(context,context.checkSelfPermission("android.permission.ACTIVITY_RECOGNITION")==0);
    }
    static void register(final Context context, final boolean steps) {
        final SharedPreferences store = context.getSharedPreferences(STORE, 0);
        if (context.checkCallingOrSelfPermission("android.permission.BODY_SENSORS") != 0
                || context.checkCallingOrSelfPermission("android.permission.BODY_SENSORS_BACKGROUND") != 0) {
            store.edit().putString("status", "permission").apply();
            Log.w(TAG, "Body sensor permissions missing");
            return;
        }
        try {
            final ListenableFuture<Void> registration = HealthServices.getClient(context)
                .getPassiveMonitoringClient().setPassiveListenerServiceAsync(HeartRateService.class,
                    PassiveListenerConfig.builder().setDataTypes(steps ? new java.util.HashSet<>(java.util.Arrays.asList(DataType.HEART_RATE_BPM,DataType.STEPS_DAILY)) : Collections.singleton(DataType.HEART_RATE_BPM)).build());
            registration.addListener(new Runnable() {
                @Override public void run() {
                    try {
                        registration.get();
                        store.edit().putString("status", "registered").apply();
                        Log.i(TAG, "Passive registered, steps=" + steps);
                        // Deliver any already buffered values; this starts no active measurement.
                        HealthServices.getClient(context).getPassiveMonitoringClient().flushAsync();
                    } catch (Exception error) {
                        if(steps){register(context,false);return;}
                        store.edit().putString("status", "error").apply();
                        Log.e(TAG, "Passive registration failed", error);
                    }
                }
            }, new Executor() { @Override public void execute(Runnable task) { task.run(); } });
        } catch (RuntimeException error) {
            store.edit().putString("status", "error").apply();
            if(steps){register(context,false);return;}
            Log.e(TAG, "Health Services unavailable", error);
        }
    }
    @Override public void onNewDataPointsReceived(DataPointContainer container) {
        SharedPreferences store = getSharedPreferences(STORE, 0);
        long newest = 0;
        int bpm = 0;
        long now = System.currentTimeMillis();
        long bootTime = now - SystemClock.elapsedRealtime();
        for (SampleDataPoint<Double> point : container.getData(DataType.HEART_RATE_BPM)) {
            long measured = bootTime + point.getTimeDurationFromBoot().toMillis();
            double value = point.getValue();
            if (measured > newest && measured <= now && value > 0 && value <= 300) {
                newest = measured;
                bpm = (int) Math.round(value);
            }
        }
        long latest=0;
        int daily=-1;
        for (androidx.health.services.client.data.IntervalDataPoint<Long> point :
                container.getData(DataType.STEPS_DAILY)) {
            long end=bootTime+point.getEndDurationFromBoot().toMillis();
            long count=point.getValue();
            if(end>latest && end<=now && count>=0 && count<=Integer.MAX_VALUE){
                latest=end; daily=(int)count;
            }
        }
        if(bpm==0 && daily<0)return;
        long midnight=0;
        if(daily>=0){
            java.util.Calendar local=java.util.Calendar.getInstance();
            local.setTimeInMillis(now);
            local.set(java.util.Calendar.HOUR_OF_DAY,0);
            local.set(java.util.Calendar.MINUTE,0);
            local.set(java.util.Calendar.SECOND,0);
            local.set(java.util.Calendar.MILLISECOND,0);
            midnight=local.getTimeInMillis();
        }
        int flags=changes(now,midnight,store.getLong("measured_at",0),newest,bpm,
                store.getLong("steps_at",0),latest,store.getInt("steps",-1),daily);
        if(flags==0)return;
        SharedPreferences.Editor edit=store.edit();
        if((flags&2)!=0)edit.putInt("steps",daily).putLong("steps_at",latest);
        if ((flags&1)!=0) {
            edit.putInt("bpm", bpm).putLong("measured_at", newest);
            Log.i(TAG, "Passive heart rate received");
        }
        edit.apply();
    }
    @Override public void onPermissionLost() {
        getSharedPreferences(STORE, 0).edit().putString("status", "permission").apply();
    }
}

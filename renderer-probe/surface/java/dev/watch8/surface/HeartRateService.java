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
    static native int changes(long now, int localMinute, long oldPulse, long pulse,
        int bpm, long oldStepTime, long stepTime, int oldSteps, int steps, int oldOffset, int offset);
    private static native boolean needsInitialData(long now, long measured, int bpm);
    static final String REVISION = "health_revision";
    static final String STORE = "heart_rate";
    static final String TAG = "RustClockHealth";
    static void register(final Context context) {
        register(context,context.checkSelfPermission("android.permission.ACTIVITY_RECOGNITION")==0);
    }
    static void register(final Context context, final boolean steps) {
        final SharedPreferences store = context.getSharedPreferences(STORE, 0);
        if (context.checkSelfPermission("android.permission.BODY_SENSORS") != 0
                || context.checkSelfPermission("android.permission.BODY_SENSORS_BACKGROUND") != 0) {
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
                        if (!"registered".equals(store.getString("status", ""))) {
                            store.edit().putString("status", "registered").apply();
                        }
                        boolean initial = needsInitialData(System.currentTimeMillis(),
                            store.getLong("measured_at", 0), store.getInt("bpm", 0));
                        Log.i(TAG, "Passive registered, steps=" + steps + ", initialFlush=" + initial);
                        if (initial) {
                            try {
                                HealthServices.getClient(context).getPassiveMonitoringClient().flushAsync();
                            } catch (RuntimeException unavailable) {
                                Log.w(TAG, "Waiting for normal passive delivery");
                            }
                        }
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
        accept(getSharedPreferences(STORE, 0), container);
    }
    static synchronized void accept(SharedPreferences store, DataPointContainer container) {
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
        HealthStore.save(store,now,newest,bpm,latest,daily);
    }
    static void clear(Context context) {
        HealthServices.getClient(context).getPassiveMonitoringClient().clearPassiveListenerServiceAsync();
    }
    @Override public void onPermissionLost() {
        getSharedPreferences(STORE, 0).edit().putString("status", "permission").apply();
    }
}

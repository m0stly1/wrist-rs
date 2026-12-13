package dev.watch8.surface;

import android.app.Activity;
import android.content.SharedPreferences;
import android.os.Bundle;
import android.os.SystemClock;
import android.util.Log;
import androidx.health.services.client.data.DataPointContainer;
import androidx.health.services.client.data.DataPoints;
import java.time.Duration;
import java.util.Arrays;

public final class HealthCheck extends Activity {
    private static void check(boolean ok,String name){
        if(!ok)throw new AssertionError(name);
    }
    @Override public void onCreate(Bundle state){
        super.onCreate(state);
        try {
            check("dev.watch8.healthcheck".equals(getPackageName()),"isolated package");
            SharedPreferences data=getSharedPreferences("synthetic",0);
            data.edit().clear().apply();
            long t=SystemClock.elapsedRealtime();
            Duration a=Duration.ofMillis(t-4000), b=Duration.ofMillis(t-2000);
            DataPointContainer mixed=new DataPointContainer(Arrays.asList(
                DataPoints.heartRate(68.0,b), DataPoints.heartRate(63.0,a),
                DataPoints.heartRate(100.0,Duration.ofMillis(t+60000)),
                DataPoints.dailySteps(1234L,a,b)));
            HeartRateService.accept(data,mixed);
            check(data.getInt("bpm",-1)==68 && data.getInt("steps",-1)==1234,"combined batch");
            check(data.getInt(HeartRateService.REVISION,0)==1,"one update");
            long stamp=data.getLong("measured_at",0);
            HeartRateService.accept(data,new DataPointContainer(Arrays.asList(
                DataPoints.heartRate(59.0,a), DataPoints.dailySteps(1234L,a,Duration.ofMillis(t-1000)))));
            check(data.getInt(HeartRateService.REVISION,0)==1,"ignore older pulse and repeated steps");
            HeartRateService.accept(data,new DataPointContainer(Arrays.asList(
                DataPoints.heartRate(68.0,Duration.ofMillis(t-500)))));
            check(data.getLong("measured_at",0)>stamp && data.getInt(HeartRateService.REVISION,0)==2,
                "same bpm newer time");
            HeartRateService.accept(data,new DataPointContainer(Arrays.asList(
                DataPoints.dailySteps(1235L,a,Duration.ofMillis(t-300)))));
            check(data.getInt("steps",0)==1235 && data.getInt(HeartRateService.REVISION,0)==3,"step only");
            Log.i("WristHealthTest","PASS mixed, ordering, future, duplicates, pulse refresh, step only");
        } catch(Throwable error){Log.e("WristHealthTest","FAIL",error);}
        finally {finish();}
    }
}

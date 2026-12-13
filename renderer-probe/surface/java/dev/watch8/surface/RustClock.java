package dev.watch8.surface;

import android.support.wearable.watchface.WatchFaceService;
import android.content.SharedPreferences;
import android.os.BatteryManager;
import android.view.Surface;
import android.view.SurfaceHolder;


public final class RustClock extends WatchFaceService {
    static { System.loadLibrary("rustclock"); }
    private static native long update(Surface surface, long now, int localMinute,
        long measured, int pulse, long stamp, int stampOffset, int steps, int battery,
        boolean ambient, long previous, int previousSteps);
    private static int engines;
    @Override public Engine onCreateEngine() { return new ClockEngine(); }
    private final class ClockEngine extends WatchFaceService.Engine
            implements SharedPreferences.OnSharedPreferenceChangeListener {
        private java.util.TimeZone zone=java.util.TimeZone.getDefault();
        private SharedPreferences heart;
        private BatteryManager battery;
        private long prev=-1;
        private int previousSteps=-1;
        private boolean ready;
        @Override public void onCreate(SurfaceHolder holder) {
            super.onCreate(holder);
            holder.setFormat(android.graphics.PixelFormat.RGBA_8888);
            battery=(BatteryManager)getSystemService(BATTERY_SERVICE);
            heart=getSharedPreferences(HeartRateService.STORE,0);
            heart.registerOnSharedPreferenceChangeListener(this);
            if (++engines==1) HeartRateService.register(RustClock.this);
        }
        @Override public void onSharedPreferenceChanged(SharedPreferences prefs, String key) {
            if (isVisible() && !isInAmbientMode() && ("measured_at".equals(key) || "steps_at".equals(key))) draw(false);
        }
        @Override public void onVisibilityChanged(boolean visible) {
            super.onVisibilityChanged(visible);
            if (visible) {
                java.util.TimeZone current=java.util.TimeZone.getDefault();
                zone=current;
                draw(false);
            }
        }
        @Override public void onTimeTick(){super.onTimeTick(); if(isVisible())draw(false);}
        @Override public void onAmbientModeChanged(boolean value){
            super.onAmbientModeChanged(value); if(isVisible())draw(true);
        }
        @Override public void onSurfaceChanged(SurfaceHolder holder,int format,int w,int h){
            super.onSurfaceChanged(holder,format,w,h);
            ready=true; prev=-1; draw(true);
        }
        @Override public void onSurfaceRedrawNeeded(SurfaceHolder holder){draw(true);}
        @Override public void onSurfaceDestroyed(SurfaceHolder holder){
            ready=false;prev=-1;super.onSurfaceDestroyed(holder);
        }
        private void draw(boolean force){
            if(!ready || heart==null) return;
            Surface surface=getSurfaceHolder().getSurface();
            if(surface==null || !surface.isValid())return;
            long now=System.currentTimeMillis();
            boolean dim=isInAmbientMode();
            long stamp=dim?0:heart.getLong("steps_at",0);
            int steps=stamp>0?heart.getInt("steps",-1):-1;
            long measured=dim?0:heart.getLong("measured_at",0);
            int pulse=measured>0?heart.getInt("bpm",0):0;
            int charge=dim?-1:battery.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY);
            int localMinute=(int)Math.floorDiv(now+zone.getOffset(now),60000L);
            long next=update(surface,now,localMinute,measured,pulse,stamp,
                stamp>0?zone.getOffset(stamp):0,steps,charge,dim,force?-1:prev,previousSteps);
            if(next<0){
                prev=-1;
                android.util.Log.e("RustSurface","render failed "+next);
                return;
            }
            if(prev<0)android.util.Log.i("RustSurface","native frame posted");
            prev=next;
            previousSteps=steps;
        }
        @Override public void onDestroy(){
            ready=false;
            if(heart!=null)heart.unregisterOnSharedPreferenceChangeListener(this);
            if(--engines==0) {
                try { androidx.health.services.client.HealthServices.getClient(RustClock.this)
                    .getPassiveMonitoringClient().clearPassiveListenerServiceAsync(); }
                catch(RuntimeException ignored){}
            }
            super.onDestroy();
        }
    }
}

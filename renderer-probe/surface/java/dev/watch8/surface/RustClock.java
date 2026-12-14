package dev.watch8.surface;

import android.support.wearable.watchface.WatchFaceService;
import android.app.KeyguardManager;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.SharedPreferences;
import android.os.PowerManager;
import android.os.BatteryManager;
import android.view.Surface;
import android.view.SurfaceHolder;


public final class RustClock extends WatchFaceService {
    static { System.loadLibrary("rustclock"); }
    private static native long update(Surface surface, long now, int localMinute,
        long measured, int pulse, long stamp, int stampOffset, int steps, int battery,
        boolean ambient, long previous, int previousSteps);
    private static int engines;
    static boolean running(){return engines>0;}
    @Override public Engine onCreateEngine() { return new ClockEngine(); }
    private final class ClockEngine extends WatchFaceService.Engine
            implements SharedPreferences.OnSharedPreferenceChangeListener {
        private java.util.TimeZone zone=java.util.TimeZone.getDefault();
        private SharedPreferences heart;
        private BatteryManager battery;
        private KeyguardManager keyguard;
        private PowerManager power;
        private boolean redacted=true;
        private final BroadcastReceiver privacy=new BroadcastReceiver(){
            @Override public void onReceive(Context context,Intent intent){
                if(Intent.ACTION_SCREEN_OFF.equals(intent.getAction())) hideReadings();
                else if(isVisible()) draw(false);
            }
        };
        private void hideReadings(){
            if(!redacted) draw(true,true);
        }
        private long measuredAt, stepTime;
        private int cachedBpm, cachedSteps;
        private boolean healthDirty=true;
        private void refreshHealth(){
            boolean permitted=!"permission".equals(heart.getString("status",""));
            measuredAt=permitted?heart.getLong("measured_at",0):0;
            cachedBpm=measuredAt>0?heart.getInt("bpm",0):0;
            stepTime=permitted?heart.getLong("steps_at",0):0;
            cachedSteps=stepTime>0?heart.getInt("steps",-1):-1;
            healthDirty=false;
        }
        private long prev=-1;
        private int previousSteps=-1;
        private boolean ready;
        @Override public void onCreate(SurfaceHolder holder) {
            super.onCreate(holder);
            holder.setFormat(android.graphics.PixelFormat.RGBA_8888);
            battery=(BatteryManager)getSystemService(BATTERY_SERVICE);
            keyguard=getSystemService(KeyguardManager.class);
            power=getSystemService(PowerManager.class);
            IntentFilter filter=new IntentFilter(Intent.ACTION_SCREEN_OFF);
            filter.addAction(Intent.ACTION_USER_PRESENT);
            filter.addAction(Intent.ACTION_SCREEN_ON);
            registerReceiver(privacy,filter);
            heart=getSharedPreferences(HeartRateService.STORE,0);
            heart.registerOnSharedPreferenceChangeListener(this);
            if (++engines==1) HeartRateService.register(RustClock.this);
        }
        @Override public void onSharedPreferenceChanged(SharedPreferences prefs, String key) {
            if (key!=null && !HeartRateService.REVISION.equals(key) && !"status".equals(key)) return;
            healthDirty=true;
            if (isVisible() && !isInAmbientMode()) draw(false);
        }
        @Override public void onVisibilityChanged(boolean visible) {
            super.onVisibilityChanged(visible);
            if (visible) {
                java.util.TimeZone current=java.util.TimeZone.getDefault();
                zone=current;
                draw(false);
            } else hideReadings();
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
            boolean hide=!isVisible() || isInAmbientMode() || isPreview()
                || power==null || !power.isInteractive() || keyguard==null
                || keyguard.isKeyguardLocked() || keyguard.isDeviceLocked();
            draw(force,hide);
        }
        private void draw(boolean force,boolean dim){
            if(!ready || heart==null) return;
            Surface surface=getSurfaceHolder().getSurface();
            if(surface==null || !surface.isValid())return;
            long now=System.currentTimeMillis();
            force |= redacted!=dim;
            if(!dim && healthDirty)refreshHealth();
            long stamp=dim?0:stepTime;
            int steps=dim?-1:cachedSteps;
            long measured=dim?0:measuredAt;
            int pulse=dim?0:cachedBpm;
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
            if(redacted!=dim) android.util.Log.d("RustSurface","private frame="+dim);
            redacted=dim;
            prev=next;
            previousSteps=steps;
        }
        @Override public void onDestroy(){
            ready=false;
            if(heart!=null){
                unregisterReceiver(privacy);
                heart.unregisterOnSharedPreferenceChangeListener(this);
            }
            if(--engines==0) {
                try { HeartRateService.clear(RustClock.this); }
                catch(RuntimeException ignored){}
            }
            super.onDestroy();
        }
    }
}

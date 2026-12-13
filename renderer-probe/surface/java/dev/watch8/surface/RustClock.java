package dev.watch8.surface;

import android.support.wearable.watchface.WatchFaceService;
import android.content.SharedPreferences;
import android.os.BatteryManager;
import android.view.Surface;
import android.view.SurfaceHolder;
import java.util.Calendar;

public final class RustClock extends WatchFaceService {
    static { System.loadLibrary("rustclock"); }
    static native int render(Surface surface, int time, int month, int day, int weekday,
        int bpm, int age, int battery, int steps, boolean ambient, int previous,
        boolean pulseChanged, boolean ageChanged, boolean menu);
    static native long health(long now,long midnightLocal,long measured,long stamp,int stampOffset,int count);
    private static int engines;
    @Override public Engine onCreateEngine() { return new ClockEngine(); }
    private final class ClockEngine extends WatchFaceService.Engine
            implements SharedPreferences.OnSharedPreferenceChangeListener {
        private java.util.TimeZone zone=java.util.TimeZone.getDefault();
        private final Calendar calendar=Calendar.getInstance(zone);
        private SharedPreferences heart;
        private BatteryManager battery;
        private int prev=-1,date,level,steps,bpm,elapsed;
        private boolean ambient,ready;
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
                if(!zone.equals(current)){zone=current;calendar.setTimeZone(zone);}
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
            calendar.setTimeInMillis(now);
            int today=calendar.get(Calendar.YEAR)*400+calendar.get(Calendar.DAY_OF_YEAR);
            int time=calendar.get(Calendar.HOUR_OF_DAY)*60+calendar.get(Calendar.MINUTE);
            boolean dim=isInAmbientMode();
            long values=-1L;
            if(!dim){
                long stamp=heart.getLong("steps_at",0);
                long midnightLocal=now+zone.getOffset(now)-time*60000L
                    -calendar.get(Calendar.SECOND)*1000L-calendar.get(Calendar.MILLISECOND);
                values=health(now,midnightLocal,heart.getLong("measured_at",0),
                    stamp,stamp>0?zone.getOffset(stamp):0,heart.getInt("steps",-1));
            }
            int minutes=(int)(values>>32), count=(int)values;
            int pulse=minutes<0?0:heart.getInt("bpm",0);
            int charge=dim?-1:battery.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY);
            if(charge<0 || charge>100)charge=-1;
            boolean full=force || prev<0 || today!=date || dim!=ambient || level!=charge || steps!=count;
            if(!full && time==prev && pulse==bpm && elapsed==minutes)return;
            int rc=render(surface,time,calendar.get(Calendar.MONTH)+1,calendar.get(Calendar.DAY_OF_MONTH),
                    calendar.get(Calendar.DAY_OF_WEEK)-1,pulse,Math.max(0,minutes),charge,count,dim,
                    full?-1:prev,pulse!=bpm,minutes!=elapsed || (bpm==0)!=(pulse==0),false);
            if(rc<0){prev=-1;android.util.Log.e("RustSurface","render failed "+rc);return;}
            if(prev<0)android.util.Log.i("RustSurface","native frame posted");
            prev=time;date=today;ambient=dim;level=charge;steps=count;bpm=pulse;elapsed=minutes;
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

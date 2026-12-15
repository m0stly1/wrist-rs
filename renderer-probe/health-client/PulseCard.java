package dev.watch8.surface;

import android.app.KeyguardManager;
import android.app.PendingIntent;
import android.app.WallpaperManager;
import android.content.BroadcastReceiver;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.ComponentName;
import android.content.Context;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.drawable.Icon;
import android.support.wearable.complications.*;
import android.util.Log;
import java.util.HashSet;
import java.util.Set;
import java.util.TimeZone;

public class PulseCard extends ComplicationProviderService {
    static { System.loadLibrary("rustclock"); }
    private static native boolean paint(int[] pixels,int bpm,int minute);
    private static final String FACE="pulse_wallpaper";
    private static final String IDS="pulse_cards";
    private static final String STEP_PREFIX="s:";
    private static final long MAX_AGE=6*60*60*1000L;
    private static SharedPreferences prefs(Context context){
        return context.getSharedPreferences(HeartRateService.STORE,0);
    }
    static boolean active(Context context){
        return !prefs(context).getStringSet(IDS,java.util.Collections.emptySet()).isEmpty();
    }
    private static boolean has(Set<String> ids,boolean steps){
        for(String id:ids)if(id.startsWith(STEP_PREFIX)==steps)return true;
        return false;
    }
    static boolean wantsSteps(Context context){
        return has(prefs(context).getStringSet(IDS,java.util.Collections.emptySet()),true);
    }
    private static final BroadcastReceiver receiver=new BroadcastReceiver(){
        @Override public void onReceive(Context context,Intent intent){
            checkFace(context);
        }
    };
    // A persisted slot ID does not imply a live Health Services registration.
    public static final class Restore extends BroadcastReceiver {
        @Override public void onReceive(Context context,Intent intent){
            if(!Intent.ACTION_BOOT_COMPLETED.equals(intent.getAction())
                    && !Intent.ACTION_MY_PACKAGE_REPLACED.equals(intent.getAction()))return;
            checkFace(context);
            if(!active(context))return;
            watchChanges(context,true);
            HeartRateService.register(context);
            changed(context,3);
            Log.i("WristPulse","Restore requested after "+intent.getAction());
        }
    }
    private static boolean listening;
    private static void watchChanges(Context context,boolean enable){
        if(listening==enable)return;
        Context app=context.getApplicationContext();
        if(enable)app.registerReceiver(receiver,new IntentFilter(Intent.ACTION_WALLPAPER_CHANGED));
        else app.unregisterReceiver(receiver);
        listening=enable;
    }
    private static int face(Context context){
        try {
            return WallpaperManager.getInstance(context).getWallpaperId(WallpaperManager.FLAG_SYSTEM);
        } catch(SecurityException unavailable){return -1;}
    }
    // Some Wear Services versions unbind the provider without delivering
    // onComplicationDeactivated. Recheck at the next passive delivery too,
    // since the application process can have been evicted between readings.
    static void checkFace(Context context){
        if(!active(context))return;
        int previous=prefs(context).getInt(FACE,-1),current=face(context);
        if(previous<0 || current<0 || previous==current)return;
        prefs(context).edit().remove(IDS).remove(FACE).apply();
        watchChanges(context,false);
        HeartRateService.clear(context);
        Log.i("WristPulse","Released previous wallpaper");
        request(context,PulseCard.class);
        request(context,StepCard.class);
    }
    private static void request(Context context,Class<?> source){
        // The bundled legacy requester omits FLAG_IMMUTABLE on API 31+.
        // Match the AndroidX update protocol without linking a second client.
        final String prefix="android.support.wearable.complications.";
        Intent update=new Intent(prefix+"ACTION_REQUEST_UPDATE_ALL")
            .setPackage("com.google.android.wearable.app");
        update.putExtra(prefix+"EXTRA_PROVIDER_COMPONENT",new ComponentName(context,source));
        Intent identity=new Intent("").setPackage(context.getPackageName());
        update.putExtra(prefix+"EXTRA_PENDING_INTENT",
            PendingIntent.getActivity(context,0,identity,PendingIntent.FLAG_IMMUTABLE));
        context.sendBroadcast(update);
    }
    static void changed(Context context,int flags){
        if(flags==0)return;
        Set<String> ids=prefs(context).getStringSet(IDS,java.util.Collections.emptySet());
        if((flags&1)!=0 && has(ids,false))request(context,PulseCard.class);
        if((flags&2)!=0 && has(ids,true))request(context,StepCard.class);
    }
    final void track(int id,boolean add){
        final SharedPreferences p=prefs(this);
        Set<String> ids=new HashSet<>(p.getStringSet(IDS,java.util.Collections.emptySet()));
        int current=add?face(this):p.getInt(FACE,-1);
        boolean newFace=add && current!=p.getInt(FACE,-1);
        if(newFace)ids.clear();
        boolean wasEmpty=ids.isEmpty();
        watchChanges(this,add || !ids.isEmpty());
        boolean hadSteps=has(ids,true);
        String key=(this instanceof StepCard?STEP_PREFIX:"")+id;
        if(!(add?ids.add(key):ids.remove(key)))return;
        p.edit().putStringSet(IDS,ids).putInt(FACE,current).apply();
        if(ids.isEmpty())watchChanges(this,false);
        if(ids.isEmpty())HeartRateService.clear(this);
        else if(wasEmpty || hadSteps!=has(ids,true))HeartRateService.register(this);
        Log.i("WristPulse","active slots="+ids.size());
    }
    @Override public void onComplicationActivated(int id,int type,ComplicationManager manager){
        track(id,true);
    }
    @Override public void onComplicationDeactivated(int id){track(id,false);}
    @Override public void onComplicationUpdate(int id,int type,ComplicationManager manager){
        if(type!=ComplicationData.TYPE_SMALL_IMAGE){manager.noUpdateRequired(id);return;}
        track(id,true);
        SharedPreferences p=prefs(this);
        long now=System.currentTimeMillis(), t=p.getLong("measured_at",0);
        KeyguardManager keyguard=getSystemService(KeyguardManager.class);
        boolean allowed=keyguard!=null && !keyguard.isDeviceLocked() && !keyguard.isKeyguardLocked()
            && checkSelfPermission("android.permission.BODY_SENSORS")==0
            && checkSelfPermission("android.permission.BODY_SENSORS_BACKGROUND")==0
            && !"permission".equals(p.getString("status",""));
        int bpm=allowed && t>0 && t<=now && now-t<MAX_AGE?p.getInt("bpm",0):0;
        int minute=(int)Math.floorMod((t+TimeZone.getDefault().getOffset(t))/60000L,1440L);
        int[] pixels=new int[224*72];
        if(!paint(pixels,bpm,minute)){manager.noUpdateRequired(id);return;}
        Bitmap bitmap=Bitmap.createBitmap(224,72,Bitmap.Config.ARGB_8888);
        bitmap.copyPixelsFromBuffer(java.nio.IntBuffer.wrap(pixels));
        ComplicationData.Builder card=new ComplicationData.Builder(type)
            .setSmallImage(Icon.createWithBitmap(bitmap))
            .setImageStyle(ComplicationData.IMAGE_STYLE_ICON)
            .setContentDescription(ComplicationText.plainText("Puls"));
        if(bpm>0)card.setEndTime(t+MAX_AGE);
        manager.updateComplicationData(id,card.build());
        Log.i("WristPulse","Rust image delivered, reading="+(bpm>0));
    }
}

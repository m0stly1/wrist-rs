package dev.watch8.surface;

import android.app.KeyguardManager;
import android.content.Context;
import android.content.SharedPreferences;
import android.support.wearable.complications.*;
import java.util.Calendar;
import java.util.TimeZone;

public final class StepCard extends PulseCard {
    private static native int today(long now,int localMinute,long stamp,int offset,int count);

    static int cached(SharedPreferences p,long now){
        long stamp=p.getLong("steps_at",0);
        if(stamp<=0)return -1;
        TimeZone zone=TimeZone.getDefault();
        return today(now,(int)Math.floorDiv(now+zone.getOffset(now),60000L),stamp,zone.getOffset(stamp),p.getInt("steps",-1));
    }

    @Override public void onComplicationUpdate(int id,int type,ComplicationManager manager){
        if(type!=ComplicationData.TYPE_SHORT_TEXT){manager.noUpdateRequired(id);return;}
        track(id,true);
        SharedPreferences p=getSharedPreferences(HeartRateService.STORE,0);
        KeyguardManager keyguard=getSystemService(KeyguardManager.class);
        boolean allowed=keyguard!=null && !keyguard.isDeviceLocked() && !keyguard.isKeyguardLocked()
            && checkSelfPermission("android.permission.ACTIVITY_RECOGNITION")==0
            && !"permission".equals(p.getString("status",""));
        long now=System.currentTimeMillis();
        int steps=allowed?cached(p,now):-1;
        String text=steps<0?"--":Integer.toString(steps);
        ComplicationData.Builder card=new ComplicationData.Builder(type)
            .setShortText(ComplicationText.plainText(text))
            .setContentDescription(ComplicationText.plainText(text+" steg"));
        if(steps>=0){
            Calendar end=Calendar.getInstance();
            end.setTimeInMillis(now);
            end.add(Calendar.DAY_OF_MONTH,1);
            end.set(Calendar.HOUR_OF_DAY,0);
            end.set(Calendar.MINUTE,0);
            end.set(Calendar.SECOND,0);
            end.set(Calendar.MILLISECOND,0);
            card.setEndTime(end.getTimeInMillis()-1);
        }
        manager.updateComplicationData(id,card.build());
    }
}

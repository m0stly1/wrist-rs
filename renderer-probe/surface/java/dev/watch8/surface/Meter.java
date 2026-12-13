package dev.watch8.surface;

import android.app.Activity;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.view.MotionEvent;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;

public final class Meter extends Activity implements SensorEventListener, SurfaceHolder.Callback {
    static { System.loadLibrary("rustclock"); }
    private static native long step(long state,float count);
    private static native long pressure(long state,float hPa);
    private static native int render(Surface target,long steps,long pressure,
                                     long oldSteps,long oldPressure,boolean force);
    private long steps=-1, pressure, oldSteps=-1, oldPressure;
    private SensorManager manager;
    private SurfaceView view;
    private boolean ready, listening, pressed;
    private float lastCount=-1, lastPressure;
    @Override public void onCreate(android.os.Bundle state){
        super.onCreate(state);
        manager=(SensorManager)getSystemService(SENSOR_SERVICE);
        view=new SurfaceView(this);
        view.getHolder().setFormat(android.graphics.PixelFormat.RGBA_8888);
        view.getHolder().addCallback(this);
        setContentView(view);
    }
    @Override public void onResume(){super.onResume(); update();}
    @Override public void onPause(){stop();super.onPause();}
    @Override public void onWindowFocusChanged(boolean focus){
        super.onWindowFocusChanged(focus);
        if(focus)update(); else stop();
    }
    private boolean listen(int type,int period){
        Sensor s=manager.getDefaultSensor(type);
        try {return s!=null && manager.registerListener(this,s,period);}
        catch(SecurityException denied){return false;}
    }
    private void update(){
        if(!ready || listening || !hasWindowFocus() || isFinishing())return;
        listening=true;
        boolean counter=listen(Sensor.TYPE_STEP_COUNTER,1000000);
        boolean barometer=listen(Sensor.TYPE_PRESSURE,1000000);
        android.util.Log.i("RustMeter","counter="+counter+" barometer="+barometer);
        if(!counter)steps=-1;
        if(!barometer)pressure=0;
        draw(true);
    }
    private void stop(){
        if(listening){listening=false;manager.unregisterListener(this);}
    }
    @Override public void onSensorChanged(SensorEvent event){
        if(!listening)return;
        float value=event.values[0];
        if(event.sensor.getType()==Sensor.TYPE_STEP_COUNTER){
            lastCount=value; steps=step(steps,value);
        } else if(event.sensor.getType()==Sensor.TYPE_PRESSURE){
            lastPressure=value; pressure=pressure(pressure,value);
        }
        draw(false);
    }
    private void draw(boolean force){
        if(!ready)return;
        int result=render(view.getHolder().getSurface(),steps,pressure,oldSteps,oldPressure,force);
        if(result>0){oldSteps=steps;oldPressure=pressure;}
        if(result<0)android.util.Log.e("RustMeter","render "+result);
    }
    public void onAccuracyChanged(Sensor sensor,int accuracy){}
    public void surfaceCreated(SurfaceHolder holder){}
    public void surfaceChanged(SurfaceHolder holder,int format,int w,int h){
        ready=true;
        if(listening)draw(true); else update();
    }
    public void surfaceDestroyed(SurfaceHolder holder){ready=false;stop();}
    @Override public boolean onTouchEvent(MotionEvent e){
        int w=view.getWidth(),h=view.getHeight();
        boolean inside=e.getX()>=w/4 && e.getX()<w*3/4 && e.getY()>=h*77/100 && e.getY()<h*87/100;
        switch(e.getActionMasked()){
            case MotionEvent.ACTION_DOWN: pressed=inside; break;
            case MotionEvent.ACTION_CANCEL: pressed=false; break;
            case MotionEvent.ACTION_UP:
                if(inside && pressed){
                    steps=step(-1,lastCount);
                    pressure=pressure(0,lastPressure);
                    draw(true);
                    view.performHapticFeedback(android.view.HapticFeedbackConstants.VIRTUAL_KEY);
                }
                pressed=false;
        }
        return true;
    }
}

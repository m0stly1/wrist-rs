package dev.watch8.surface;

import android.app.Activity;
import android.content.Intent;
import android.view.MotionEvent;
import android.view.SurfaceHolder;
import android.view.SurfaceView;

public final class Menu extends Activity implements SurfaceHolder.Callback {
    static { System.loadLibrary("rustclock"); }
    private static native int render(android.view.Surface target);
    private static native int hit(int x,int y,int width,int height);
    private static final String[] APPS={"com.samsung.android.wear.shealth",
        "com.samsung.android.watch.timer","com.samsung.android.watch.alarm","com.samsung.android.watch.compass"};
    private SurfaceView view;
    private int down=-1;
    @Override public void onCreate(android.os.Bundle state){
        super.onCreate(state);
        view=new SurfaceView(this);
        view.getHolder().setFormat(android.graphics.PixelFormat.RGBA_8888);
        view.getHolder().addCallback(this);
        setContentView(view);
    }
    public void surfaceCreated(SurfaceHolder holder){}
    public void surfaceDestroyed(SurfaceHolder holder){}
    public void surfaceChanged(SurfaceHolder holder,int format,int w,int h){
        int result=render(holder.getSurface());
        android.util.Log.i("RustSurface","menu "+result+" format "+format+" size "+w+"x"+h);
    }
    @Override public boolean onTouchEvent(MotionEvent event){
        int index=hit((int)event.getX(),(int)event.getY(),view.getWidth(),view.getHeight());
        if(event.getActionMasked()==MotionEvent.ACTION_DOWN)down=index;
        if(event.getActionMasked()==MotionEvent.ACTION_CANCEL)down=-1;
        if(event.getActionMasked()==MotionEvent.ACTION_UP && index>=0 && index==down){
            if(index==0){ startActivity(new Intent(this,Meter.class)); return true; }
            Intent intent=getPackageManager().getLaunchIntentForPackage(APPS[index-1]);
            if(intent!=null) { startActivity(intent); finish(); }
            else android.widget.Toast.makeText(this,"Appen saknas",0).show();
        }
        return true;
    }
}

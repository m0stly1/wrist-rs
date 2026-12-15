package dev.watch8.surface;

import android.app.Service;
import android.content.*;
import android.os.*;
import android.util.Log;

public final class HeartRateService extends Service {
    static { System.loadLibrary("rustclock"); }
    static native int changes(long now, int localMinute, long oldPulse, long pulse,
        int bpm, long oldStepTime, long stepTime, int oldSteps, int steps, int oldOffset, int offset);
    private static native boolean needsInitialData(long now, long measured, int bpm);
    static final String REVISION = "health_revision";
    static final String STORE = "heart_rate";
    static final String TAG = "RustClockHealth";
    private static native byte[] request(boolean probe, int mode);
    static native boolean parse(byte[] event, long uptime, long[] values);
    private static final String PREFIX="androidx.health.services.client.impl.";
    private static final String API=PREFIX+"IPassiveMonitoringApiService";
    private static final String CALLBACK=PREFIX+"internal.IStatusCallback";
    private static final String LISTENER=PREFIX+"IPassiveListenerService";
    private static final String PROVIDER="com.google.android.wearable.healthservices";
    private static final String PROBE="dev.watch8.healthcheck";
    private static final int VERSION=1, FLUSH=7, REGISTER=11, CLEAR=13;
    private static final Handler MAIN=new Handler(Looper.getMainLooper());
    private static Connection active;

    static void register(Context context) {
        if(context.checkSelfPermission("android.permission.BODY_SENSORS")!=0 ||
            context.checkSelfPermission("android.permission.BODY_SENSORS_BACKGROUND")!=0) {
            context.getSharedPreferences(STORE,0).edit().putString("status","permission").apply();
            return;
        }
        start(context,REGISTER);
    }
    static void clear(Context context) {
        if(!PulseCard.active(context) && !RustClock.running())start(context,CLEAR);
    }
    private static void start(Context context,int op) {
        if(active!=null)active.close();
        active=new Connection(context.getApplicationContext(),op);
        active.bind();
    }
    private static final class Connection implements ServiceConnection {
        final Context app;
        final boolean probe;
        final SharedPreferences store;
        boolean steps,bound;
        int op;
        IBinder service;
        final Runnable timeout=()->fail("timeout");
        Connection(Context app,int op){
            this.app=app;
            this.op=op;
            probe=PROBE.equals(app.getPackageName());
            store=app.getSharedPreferences(STORE,0);
            steps=(PulseCard.wantsSteps(app) || !PulseCard.active(app)) && app.checkSelfPermission("android.permission.ACTIVITY_RECOGNITION")==0;
        }
        void bind(){
            try {
                Intent intent=new Intent("hs.passiveclient.BIND").setPackage(PROVIDER);
                bound=app.bindService(intent,this,Context.BIND_AUTO_CREATE);
                if(bound)MAIN.postDelayed(timeout,10000);
                else fail("bind");
            } catch(RuntimeException e){fail(e.toString());}
        }
        void close(){
            MAIN.removeCallbacks(timeout);
            if(bound){app.unbindService(this);bound=false;}
            if(active==this)active=null;
        }
        void fail(String why){
            if(active!=this)return;
            Log.w(TAG,"wire op="+op+" failed "+why);
            if(op==REGISTER)store.edit().putString("status","error").apply();
            close();
        }
        public void onServiceDisconnected(ComponentName name){fail("disconnected");}
        public void onBindingDied(ComponentName name){fail("binding died");}
        public void onNullBinding(ComponentName name){fail("null binding");}
        public void onServiceConnected(ComponentName name,IBinder remote){
            if(active!=this)return;
            service=remote;
            send();
        }
        void send(){
            final int operation=op;
            final boolean includeSteps=steps;
            new Thread(()->{
                try {
                    int version=call(VERSION,null,false);
                    if(version<4)throw new RemoteException("unsupported version "+version);
                    Log.i(TAG,"wire api="+version+" op="+operation+" steps="+includeSteps);
                    Binder status=new Binder(){
                        {attachInterface(null,CALLBACK);}
                        @Override protected boolean onTransact(int code,Parcel data,Parcel reply,int flags)
                                throws RemoteException {
                            if(code!=1 && code!=2)return super.onTransact(code,data,reply,flags);
                            data.enforceInterface(CALLBACK);
                            MAIN.post(()->complete(operation,includeSteps,code==1));
                            return true;
                        }
                    };
                    call(operation,status,includeSteps);
                } catch(Exception e){MAIN.post(()->fail(e.toString()));}
            },"WristHealth").start();
        }
        int call(int operation,Binder status,boolean includeSteps) throws RemoteException {
            Parcel data=Parcel.obtain(),reply=Parcel.obtain();
            try {
                data.writeInterfaceToken(API);
                if(operation!=VERSION){
                    if(operation==CLEAR)data.writeString(app.getPackageName());
                    else {
                        data.writeInt(1);
                        data.writeByteArray(request(probe,operation==FLUSH?0:includeSteps?2:1));
                    }
                    data.writeStrongBinder(status);
                }
                if(!service.transact(operation,data,reply,0))throw new RemoteException("unknown method");
                reply.readException();
                return operation==VERSION?reply.readInt():0;
            } finally {reply.recycle();data.recycle();}
        }
        void complete(int operation,boolean includeSteps,boolean success){
            if(active!=this || operation!=op || steps!=includeSteps)return;
            if(!success){
                if(op==REGISTER && steps){steps=false;send();return;}
                fail("rejected");return;
            }
            Log.i(TAG,"wire accepted op="+op+" steps="+steps);
            if(op==REGISTER){
                store.edit().putString("status","registered").apply();
                long now=System.currentTimeMillis();
                if(needsInitialData(now,store.getLong("measured_at",0),store.getInt("bpm",0))
                        || (steps && StepCard.cached(store,now)<0)){
                    op=FLUSH;send();return;
                }
            }
            close();
        }
    }

    private final Binder listener=new Binder(){
        {attachInterface(null,LISTENER);}
        @Override protected boolean onTransact(int code,Parcel data,Parcel reply,int flags)
                throws RemoteException {
            if(code!=1 && code!=2)return super.onTransact(code,data,reply,flags);
            data.enforceInterface(LISTENER);
            if(code==2 && data.readInt()!=0)receive(data.createByteArray());
            if(reply!=null){
                reply.writeNoException();
                if(code==1)reply.writeInt(1);
            }
            return true;
        }
    };
    @Override public IBinder onBind(Intent intent){return listener;}
    private void receive(byte[] payload){
        MAIN.post(()->PulseCard.checkFace(getApplicationContext()));
        long now=System.currentTimeMillis(),elapsed=SystemClock.elapsedRealtime();
        long[] values=new long[4];
        if(!parse(payload,elapsed,values)){Log.w(TAG,"wire invalid event");return;}
        SharedPreferences store=getSharedPreferences(STORE,0);
        if(values[0]<0){store.edit().putString("status","permission").apply();PulseCard.changed(this,3);return;}
        long boot=now-elapsed;
        int changed=HealthStore.save(store,now,values[0]==0?0:boot+values[0],(int)values[1],
            values[2]==0?0:boot+values[2],(int)values[3]);
        PulseCard.changed(this,changed);
        if(PROBE.equals(getPackageName()))Log.i(TAG,"wire delivered pulse="+(values[0]>0)+" steps="+(values[2]>0));
    }
}

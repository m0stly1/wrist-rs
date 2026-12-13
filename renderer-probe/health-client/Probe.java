package dev.watch8.surface;

public final class Probe extends android.app.Activity {
    @Override public void onCreate(android.os.Bundle state) {
        super.onCreate(state);
        // AndroidX 1.1.0 synthetic event. Decode only, never store the fixture.
        String hex="0a450a430a220a0f0a0948656172745261746510021801120919000000000020524018dc0b20dc0b0a1d0a110a0b4461696c7920537465707310011802120310944d186420a40d";
        byte[] bytes=new byte[hex.length()/2];
        for(int i=0;i<bytes.length;i++)bytes[i]=(byte)Integer.parseInt(hex.substring(i*2,i*2+2),16);
        long[] result=new long[4];
        if(!HeartRateService.parse(bytes,1800,result) ||
                !java.util.Arrays.equals(result,new long[]{1500,73,1700,9876}))
            throw new AssertionError("AndroidX mixed event");
        android.util.Log.i("RustClockHealth","wire JNI mixed fixture PASS");
        if(getIntent().getBooleanExtra("clear",false)) HeartRateService.clear(this);
        else HeartRateService.register(this);
        finish();
    }
}

import android.content.ComponentName;
import java.lang.reflect.Method;

/** Runs with the existing ADB shell UID; does not obtain root or modify APKs. */
public class SetWallpaper {
    public static void main(String[] args) throws Exception {
        Class<?> sm = Class.forName("android.os.ServiceManager");
        Object binder = sm.getMethod("getService", String.class).invoke(null, "wallpaper");
        Class<?> stub = Class.forName("android.app.IWallpaperManager$Stub");
        Object service = stub.getMethod("asInterface", android.os.IBinder.class).invoke(null, binder);
        if (args.length == 0) {
            for (Method method : service.getClass().getMethods()) {
                if (method.getName().contains("setWallpaperComponent")) System.out.println(method);
            }
            return;
        }
        ComponentName component = ComponentName.unflattenFromString(args[0]);
        if (component == null) throw new IllegalArgumentException("Expected PACKAGE/CLASS");
        Method setter = service.getClass().getMethod("setWallpaperComponent", ComponentName.class);
        setter.invoke(service, component);
        System.out.println("Requested wallpaper component: " + component);
    }
}

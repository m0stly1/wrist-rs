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
        if (args.length == 1) {
            service.getClass().getMethod("setWallpaperComponent", ComponentName.class)
                .invoke(service, component);
        } else {
            if (args.length != 2) throw new IllegalArgumentException("Expected component and role");
            int which;
            switch (args[1]) {
                case "system": which = android.app.WallpaperManager.FLAG_SYSTEM; break;
                case "lock": which = android.app.WallpaperManager.FLAG_LOCK; break;
                case "both": which = android.app.WallpaperManager.FLAG_SYSTEM
                        | android.app.WallpaperManager.FLAG_LOCK; break;
                default: throw new IllegalArgumentException("Expected system, lock or both");
            }
            Class<?> type = Class.forName("android.app.wallpaper.WallpaperDescription");
            Class<?> builder = Class.forName(type.getName() + "$Builder");
            Object spec = builder.getConstructor().newInstance();
            builder.getMethod("setComponent", ComponentName.class).invoke(spec, component);
            Object description = builder.getMethod("build").invoke(spec);
            service.getClass().getMethod("setWallpaperComponentChecked", type,
                String.class, int.class, int.class)
                .invoke(service, description, "com.android.shell", which, 0);
        }
        System.out.println("Requested wallpaper component: " + component);
    }
}

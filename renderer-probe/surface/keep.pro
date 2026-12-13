-keep class dev.watch8.surface.** { *; }
-keepclassmembers class * implements android.os.Parcelable { public static ** CREATOR; }
-keepclassmembers class * extends **.GeneratedMessageLite { <fields>; }
-keepclassmembers class * extends **.GeneratedMessageLite$Builder { <fields>; }
-keepattributes Signature,InnerClasses,EnclosingMethod,*Annotation*
-dontobfuscate
-dontwarn com.google.errorprone.annotations.**
-dontwarn com.google.j2objc.annotations.**
-dontwarn javax.annotation.**
-dontwarn org.jetbrains.annotations.**

# Compile-only annotations referenced by wearable-support.
-dontwarn androidx.annotation.CallSuper
-dontwarn androidx.annotation.ColorInt
-dontwarn androidx.annotation.Nullable
-dontwarn androidx.annotation.RequiresPermission

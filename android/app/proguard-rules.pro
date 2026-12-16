# Aggressive size & performance R8 optimization rules for Play Any Android
-optimizationpasses 3
-keep class com.neflim.playany.widget.** { *; }
-keep class com.neflim.playany.player.** { *; }
-dontwarn androidx.media3.**
-dontwarn okhttp3.**

# Strip verbose debug logging in release APK
-assumenosideeffects class android.util.Log {
    public static int v(...);
    public static int d(...);
    public static int i(...);
}

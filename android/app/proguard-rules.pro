# Keep Media3 and Play Any classes clean under R8
-keep class com.neflim.playany.widget.** { *; }
-keep class com.neflim.playany.player.** { *; }
-dontwarn androidx.media3.**

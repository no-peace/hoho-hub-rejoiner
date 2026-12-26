# Hoho Rejoiner – keep readable app class names (manifest entry points are kept by AAPT2)
# while allowing R8 to shrink and optimize unused code cleanly.
-keepnames class com.hohohub.rejoiner.**
-keep class com.topjohnwu.superuser.** { *; }
-dontwarn com.google.mlkit.**

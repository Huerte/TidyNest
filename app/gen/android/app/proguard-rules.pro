# The page calls these by name; shrinking the code must not remove or rename them.
-keepclassmembers class * {
    @android.webkit.JavascriptInterface <methods>;
}

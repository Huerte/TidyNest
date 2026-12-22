package io.github.huerte.tidynest

import android.Manifest
import android.app.AppOpsManager
import android.app.UiModeManager
import android.app.usage.StorageStatsManager
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.os.Process
import android.provider.Settings
import android.view.View
import android.webkit.JavascriptInterface
import android.webkit.MimeTypeMap
import android.webkit.WebView
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.core.content.FileProvider
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import java.io.File
import kotlin.concurrent.thread
import org.json.JSONArray
import org.json.JSONObject

class MainActivity : TauriActivity() {
  private var page: WebView? = null

  /** The page's background, known before the page is there: the colours chosen in the app, or the phone's own. */
  private fun background(): Int {
    val dark = when (getSharedPreferences("look", MODE_PRIVATE).getString("theme", "auto")) {
      "dark" -> true
      "light" -> false
      else -> resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
    }
    return Color.parseColor(if (dark) "#202020" else "#ffffff")
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    window.decorView.setBackgroundColor(background())
    // Keep the page clear of the status bar, the navigation bar and the keyboard.
    ViewCompat.setOnApplyWindowInsetsListener(findViewById<View>(android.R.id.content)) { view, insets ->
      val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.ime())
      view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
      // The page makes room by hiding what is not needed while typing.
      val typing = insets.isVisible(WindowInsetsCompat.Type.ime())
      page?.evaluateJavascript("document.documentElement.classList.toggle('keyboard', $typing)", null)
      WindowInsetsCompat.CONSUMED
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    page = webView
    webView.setBackgroundColor(background())
    webView.addJavascriptInterface(Bridge(), "Android")
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        webView.evaluateJavascript("window.goBack?.() === true") { handled ->
          // Nothing left to close: step aside, and be where the person left it next time.
          if (handled != "true") moveTaskToBack(true)
        }
      }
    })
  }

  /** The few things only Android itself can do, used by the page as `window.Android`. */
  inner class Bridge {
    @JavascriptInterface
    fun hasAccess(): Boolean =
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) Environment.isExternalStorageManager()
      else checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED

    @JavascriptInterface
    fun askAccess() = runOnUiThread {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        val own = Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:$packageName"))
        try {
          startActivity(own)
        } catch (e: Exception) {
          startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
        }
      } else {
        requestPermissions(arrayOf(Manifest.permission.WRITE_EXTERNAL_STORAGE), 1)
      }
    }

    // ---------- The cache of other apps (see CacheHelper.kt) ----------

    /** Sizes of other apps' cache exist since Android 8. */
    @JavascriptInterface
    fun canClearCache(): Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.O

    @JavascriptInterface
    fun canSeeSizes(): Boolean {
      val ops = getSystemService(AppOpsManager::class.java)
      @Suppress("DEPRECATION")
      return ops.checkOpNoThrow(AppOpsManager.OPSTR_GET_USAGE_STATS, Process.myUid(), packageName) == AppOpsManager.MODE_ALLOWED
    }

    @JavascriptInterface
    fun askSizes() = runOnUiThread { openFirst(Intent(Settings.ACTION_USAGE_ACCESS_SETTINGS, Uri.parse("package:$packageName")), Intent(Settings.ACTION_USAGE_ACCESS_SETTINGS)) }

    /** Answers later, through window.cacheSizes: measuring a hundred apps takes a slow phone a moment. */
    @JavascriptInterface
    fun cacheSizes() {
      if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
      thread {
        val stats = getSystemService(StorageStatsManager::class.java)
        val found = JSONArray()
        for (app in otherApps()) {
          val size = try { stats.queryStatsForPackage(app.storageUuid, app.packageName, Process.myUserHandle()).cacheBytes } catch (e: Exception) { continue }
          found.put(JSONObject().put("id", app.packageName).put("name", app.loadLabel(packageManager).toString()).put("cache", size))
        }
        runOnUiThread { page?.evaluateJavascript("window.cacheSizes?.($found)", null) }
      }
    }

    @JavascriptInterface
    fun helperOn(): Boolean = CacheHelper.on != null

    @JavascriptInterface
    fun askHelper() = runOnUiThread { openFirst(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)) }

    @JavascriptInterface
    fun clearing(): Boolean = CacheHelper.running

    /** Ids of the apps whose "Clear cache" was pressed in the last run, as JSON. */
    @JavascriptInterface
    fun clearedApps(): String = org.json.JSONArray(CacheHelper.pressed).toString()

    @JavascriptInterface
    fun clearCaches(ids: String): Boolean {
      val helper = CacheHelper.on ?: return false
      val asked = JSONArray(ids).let { list -> List(list.length()) { list.getString(it) } }
      val known = otherApps().associateBy { it.packageName }
      val apps = asked.mapNotNull { known[it] }.map { CacheHelper.App(it.packageName, it.loadLabel(packageManager).toString()) }
      if (apps.isEmpty()) return false
      runOnUiThread { helper.start(apps) }
      return true
    }

    @JavascriptInterface
    fun appPage(id: String) = runOnUiThread { openFirst(CacheHelper.page(id)) }

    /** Every installed app, the system's too: a keyboard has no icon but keeps plenty of cache.
     *  Left out: this app, the screen being driven, and the parts Android draws itself with. */
    private fun otherApps() = packageManager.getInstalledApplications(0)
      .filter { it.packageName !in setOf(packageName, "android", "com.android.settings", "com.android.systemui") }

    /** Not every phone has every settings screen. */
    private fun openFirst(vararg screens: Intent) {
      for (screen in screens) if (runCatching { startActivity(screen) }.isSuccess) return
      Toast.makeText(this@MainActivity, "This phone has no such screen.", Toast.LENGTH_LONG).show()
    }

    /** Gives the bars the same colours as the page, and remembers the choice for the next time the app opens. */
    @JavascriptInterface
    fun bars(dark: Boolean, theme: String) = runOnUiThread {
      val look = getSharedPreferences("look", MODE_PRIVATE)
      if (look.getString("theme", "auto") != theme) {
        look.edit().putString("theme", theme).apply()
        // Android 12 and newer can colour the opening screen by the app's choice; older ones follow the phone.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) getSystemService(UiModeManager::class.java).setApplicationNightMode(when (theme) {
          "dark" -> UiModeManager.MODE_NIGHT_YES
          "light" -> UiModeManager.MODE_NIGHT_NO
          else -> UiModeManager.MODE_NIGHT_AUTO
        })
      }
      window.decorView.setBackgroundColor(background())
      page?.setBackgroundColor(background())
      WindowCompat.getInsetsController(window, window.decorView).run {
        isAppearanceLightStatusBars = !dark
        isAppearanceLightNavigationBars = !dark
      }
    }

    /** Opens one of the app's own two links in the browser. The page names it; it cannot pass an address. */
    @JavascriptInterface
    fun link(name: String) = runOnUiThread {
      val address = when (name) {
        "github" -> "https://github.com/Huerte/TidyNest"
        "coffee" -> "https://ko-fi.com/huerte"
        else -> return@runOnUiThread
      }
      try {
        startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(address)))
      } catch (e: Exception) {
        // A phone without a browser has nowhere to show it.
        Toast.makeText(this@MainActivity, address, Toast.LENGTH_LONG).show()
      }
    }

    /** Opens a file in whatever app handles it. Returns why not, or an empty string. */
    @JavascriptInterface
    fun open(path: String): String {
      val file = File(path)
      if (!file.exists()) return "That item is no longer there."
      if (file.isDirectory) return path.removePrefix("/storage/emulated/0/")
      return try {
        val uri = FileProvider.getUriForFile(this@MainActivity, "$packageName.fileprovider", file)
        val type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(file.extension.lowercase()) ?: "*/*"
        startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(uri, type).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
        ""
      } catch (e: Exception) {
        "No app on this phone can open it."
      }
    }
  }

  // Android 10 and older answer the question with a popup, not a settings screen.
  override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
    super.onRequestPermissionsResult(requestCode, permissions, grantResults)
    if (grantResults.firstOrNull() == PackageManager.PERMISSION_GRANTED) recreate()
  }
}

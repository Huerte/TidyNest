package io.github.huerte.tidynest

import android.accessibilityservice.AccessibilityService
import android.app.usage.StorageStatsManager
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.graphics.PixelFormat
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.Process
import android.os.SystemClock
import android.provider.Settings
import android.view.Gravity
import android.view.WindowManager
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView
import android.util.Log
import kotlin.concurrent.thread

/**
 * Android lets no app empty another app's private cache; only a person can, in Settings.
 * Once switched on by the person, this presses "Clear cache" there for each app they ticked.
 *
 * Next to that button sits one that deletes the app's data. So a button is pressed only when its text is
 * exactly what Settings itself calls "Clear cache", on the page of the app that was asked for.
 */
class CacheHelper : AccessibilityService() {
  data class App(val id: String, val name: String)

  private enum class Stage { FIND_STORAGE, FIND_BUTTON, CHECKING }

  private val clock = Handler(Looper.getMainLooper())
  private var queue = listOf<App>()
  private var at = 0
  private var again = false
  private var looking = false
  private var startedAt = 0L
  private var stage = Stage.FIND_STORAGE
  private var appSince = 0L
  private var stageSince = 0L
  private var awaySince = 0L
  private var seenSettings = false
  private var bar: LinearLayout? = null
  private var says: TextView? = null
  private var settingsApp = "com.android.settings"
  private var storageNames = listOf<String>()
  private var clearNames = listOf<String>()

  override fun onServiceConnected() { on = this }
  /** Settings drew something: look at once, not at the next tick. A burst of changes counts as one. */
  override fun onAccessibilityEvent(event: AccessibilityEvent?) {
    if (!running || looking) return
    looking = true
    clock.post(look)
  }
  private val look = Runnable {
    looking = false
    if (running) step()
  }

  /** Every change on the page matters while clearing, and none does otherwise. */
  private fun listen(closely: Boolean) {
    serviceInfo = (serviceInfo ?: return).apply {
      eventTypes = AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED or (if (closely) AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED else 0)
      notificationTimeout = 0
    }
  }
  override fun onInterrupt() = finish(false)
  override fun onDestroy() {
    finish(false)
    if (on === this) on = null
    super.onDestroy()
  }

  fun start(apps: List<App>) {
    if (running || apps.isEmpty()) return
    settingsApp = page(packageName).resolveActivity(packageManager)?.packageName ?: settingsApp
    // The words come from Settings, so this works in the phone's own language.
    storageNames = words("storage_settings_for_app", "storage_label").ifEmpty { listOf("Storage & cache", "Storage") }
    clearNames = words("clear_cache_btn_text").ifEmpty { listOf("Clear cache") }
    queue = apps
    at = 0
    again = false
    pressed = emptySet()
    seenSettings = false
    awaySince = 0
    startedAt = SystemClock.uptimeMillis()
    running = true
    listen(true)
    showBar()
    open()
    clock.post(tick)
  }

  private fun words(vararg names: String): List<String> = try {
    val res = packageManager.getResourcesForApplication(settingsApp)
    names.mapNotNull { name -> res.getIdentifier(name, "string", settingsApp).takeIf { it != 0 }?.let { res.getString(it) } }
  } catch (e: Exception) { emptyList() }

  private fun open() {
    says?.text = "Clearing cache: ${at + 1} of ${queue.size}\n${queue[at].name}"
    appSince = SystemClock.uptimeMillis()
    go(Stage.FIND_STORAGE)
    try { startActivity(page(queue[at].id)) } catch (e: Exception) { next() }
  }

  private fun go(to: Stage) { stage = to; stageSince = SystemClock.uptimeMillis() }

  private fun next() {
    at++
    if (at < queue.size) open() else check()
  }

  /** Measures what is left. Android deletes in the background, so wait while it still shrinks.
   * An app whose button was never pressed gets one more try. Pressing twice does not help the others: Android
   * keeps a little for some apps, whoever presses. */
  private fun check() {
    go(Stage.CHECKING)
    says?.text = "Checking…"
    val asked = queue
    thread {
      var left = asked
      val begun = SystemClock.uptimeMillis()
      var size = Long.MAX_VALUE
      var shrankAt = begun
      while (true) {
        val sizes = left.associateWith { cacheOf(this, it.id) }.filterValues { it >= SMALL }
        left = sizes.keys.toList()
        val now = SystemClock.uptimeMillis()
        if (sizes.values.sum() < size) { size = sizes.values.sum(); shrankAt = now }
        if (left.isEmpty() || now - shrankAt > 1500 || now - begun > 15000) break
        Thread.sleep(150)
      }
      clock.post {
        if (!running || queue !== asked) return@post
        Log.i("CacheHelper", "${asked.size} apps in ${SystemClock.uptimeMillis() - startedAt} ms, ${left.size} left")
        val missed = left.filter { it.id !in pressed }
        if (missed.isEmpty() || again) return@post finish(true)
        again = true
        queue = missed
        at = 0
        open()
      }
    }
  }

  private val tick = object : Runnable {
    override fun run() {
      if (!running) return
      step()
      // Only a safety net: changes on the page arrive as events.
      if (running) clock.postDelayed(this, 100)
    }
  }

  private fun step() {
    if (stage == Stage.CHECKING) return
    val now = SystemClock.uptimeMillis()
    val root = rootInActiveWindow
    if (root?.packageName?.toString() != settingsApp) {
      // The person went somewhere else: stop, and do not pull them back.
      if (awaySince == 0L) awaySince = now
      if (now - awaySince > (if (seenSettings) 2500 else 8000)) finish(false)
      return
    }
    awaySince = 0
    seenSettings = true
    if (now - appSince > 8000) return next()
    when (stage) {
      Stage.FIND_STORAGE -> {
        if (root.findAccessibilityNodeInfosByText(queue[at].name).isNullOrEmpty()) return
        val row = pressable(root, storageNames)
        if (row != null) {
          if (row.performAction(AccessibilityNodeInfo.ACTION_CLICK)) go(Stage.FIND_BUTTON)
        } else if (now - stageSince > 700) {
          scrollable(root)?.performAction(AccessibilityNodeInfo.ACTION_SCROLL_FORWARD)
          stageSince = now
        }
      }
      Stage.FIND_BUTTON -> {
        val button = pressable(root, clearNames)
        if (button?.isEnabled == true) {
          // Pressed means handed to Android, which carries on by itself. Whether it worked is measured at the end.
          if (button.performAction(AccessibilityNodeInfo.ACTION_CLICK)) {
            pressed = pressed + queue[at].id
            next()
          }
        } else if (now - stageSince > (if (again) 4000 else 2500)) {
          // Greyed out once the sizes are known: nothing to clear.
          next()
        }
      }
      Stage.CHECKING -> {}
    }
  }

  /** What to press for exactly one of these texts: the text itself, or the row or button around it. */
  private fun pressable(root: AccessibilityNodeInfo, texts: List<String>): AccessibilityNodeInfo? {
    for (text in texts) {
      for (found in root.findAccessibilityNodeInfosByText(text).orEmpty()) {
        if (!found.text?.toString()?.trim().equals(text.trim(), ignoreCase = true)) continue
        var node: AccessibilityNodeInfo? = found
        var up = 0
        while (node != null && up < 4) {
          if (node.isClickable) return node
          node = node.parent
          up++
        }
      }
    }
    return null
  }

  private fun scrollable(node: AccessibilityNodeInfo): AccessibilityNodeInfo? {
    if (node.isScrollable) return node
    for (i in 0 until node.childCount) node.getChild(i)?.let(::scrollable)?.let { return it }
    return null
  }

  private fun finish(comeBack: Boolean) {
    if (!running) return
    running = false
    clock.removeCallbacks(tick)
    listen(false)
    bar?.let { runCatching { getSystemService(WindowManager::class.java).removeView(it) } }
    bar = null
    says = null
    if (comeBack) startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
  }

  /** Says what is happening while Settings flips by, keeps the screen on, and can stop it. */
  private fun showBar() {
    val dp = resources.displayMetrics.density
    val text = TextView(this).apply { setTextColor(Color.WHITE); textSize = 16f; maxLines = 3 }
    val stop = Button(this).apply {
      this.text = "Stop"
      setOnClickListener { finish(true) }
    }
    val box = LinearLayout(this).apply {
      gravity = Gravity.CENTER_VERTICAL
      setBackgroundColor(Color.parseColor("#0F5BBD"))
      setPadding((16 * dp).toInt(), (10 * dp).toInt(), (16 * dp).toInt(), (10 * dp).toInt())
      addView(text, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))
      addView(stop)
    }
    val place = WindowManager.LayoutParams(
      WindowManager.LayoutParams.MATCH_PARENT, WindowManager.LayoutParams.WRAP_CONTENT,
      WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
      WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON,
      PixelFormat.TRANSLUCENT).apply { gravity = Gravity.BOTTOM }
    says = text
    bar = box
    getSystemService(WindowManager::class.java).addView(box, place)
  }

  companion object {
    /** Not worth opening a page for. The list in appcache.js leaves these out too. */
    private const val SMALL = 5_000_000L

    /** Bytes of cache one app keeps, or 0 when Android does not say. */
    fun cacheOf(from: Context, id: String): Long = try {
      val app = from.packageManager.getApplicationInfo(id, 0)
      from.getSystemService(StorageStatsManager::class.java).queryStatsForPackage(app.storageUuid, id, Process.myUserHandle()).cacheBytes
    } catch (e: Exception) { 0L }

    /** The apps whose button was pressed in the last run. */
    @Volatile var pressed = setOf<String>()
      private set
    @Volatile var on: CacheHelper? = null
      private set
    @Volatile var running = false
      private set

    /** The page in Settings about one app. */
    fun page(id: String): Intent = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:$id"))
      .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK or Intent.FLAG_ACTIVITY_NO_ANIMATION or Intent.FLAG_ACTIVITY_EXCLUDE_FROM_RECENTS)
  }
}

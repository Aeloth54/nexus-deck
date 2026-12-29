package deck.nexus

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.app.ActivityManager
import android.app.AlertDialog
import android.content.ActivityNotFoundException
import android.content.BroadcastReceiver
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import android.os.SystemClock
import android.provider.Settings
import android.text.InputType
import android.text.TextUtils
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.webkit.JavascriptInterface
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.SeekBar
import android.widget.Switch
import android.widget.TextClock
import android.widget.TextView
import android.widget.Toast
import java.net.InetSocketAddress
import java.net.Socket
import java.util.concurrent.Executors
import java.util.concurrent.Future
import java.util.concurrent.TimeUnit
import kotlin.math.abs
import org.json.JSONArray

/**
 * The dashboard is the PC's web page, unchanged. Here is only what a page can't do: finding the
 * PCs, switching between them and turning them on.
 */
class MainActivity : Activity() {
    private lateinit var net: Net
    private lateinit var screen: Screen
    private lateinit var update: Update
    private lateinit var root: FrameLayout
    private lateinit var web: WebView
    private lateinit var off: LinearLayout
    private lateinit var offText: TextView
    private lateinit var offButton: TextView
    private lateinit var list: LinearLayout
    private lateinit var listPage: View
    private lateinit var panel: LinearLayout
    private lateinit var ear: Ear

    private val work = Executors.newCachedThreadPool()
    private val beat = Executors.newSingleThreadScheduledExecutor()
    private var beating: Future<*>? = null
    private var finding: Future<*>? = null

    private var pcs = emptyList<Pc>()
    @Volatile
    private var current: Pc? = null

    /** The PCs that answered the last search. */
    private val here = LinkedHashMap<String, Pc>()

    /** They claim to be a known PC, from another address and without proving it. */
    private val odd = LinkedHashMap<String, Pc>()

    /** Found at an address written by hand: the search asks there too. */
    @Volatile
    private var typed: Pc? = null

    /** The PC has a newer version of this app. */
    private lateinit var dot: View

    /** The address the page really loaded; `null` if it couldn't. */
    private var loaded: String? = null
    private var missed = 0
    @Volatile
    private var wakeUntil = 0L

    /** The last signal didn't leave the phone. */
    private var stuck = false

    /** Since when a switched-off PC has been awaited with the screen on. */
    private var aloneSince = 0L

    /**
     * All black and minimum light, but the glass still feels: a tap turns it back on. The phone
     * may sit in a stand that covers the buttons, so the app never turns it off if the PC can't
     * turn it on again.
     */
    private lateinit var veil: View

    /** Black because the PC is missing: when it returns the screen comes back by itself. */
    private var alone = false

    /** Black because the PC turned its screens off: a tap turns them on too. */
    private var resting = false

    /** It was off and the PC vanished: since when it was turned on again, black, so that it feels taps. */
    private var rescued = 0L
    private var shown = false
    private var updating = false

    /** When the glass was last touched, and the language of a question waiting for the permission to listen. */
    private var touched = 0L
    private var finger = false
    private var asked: String? = null

    /** The pin must be put back: the app has just started, or it was removed by the app itself or by Android's gesture. */
    private var repin = true

    /** Unplugged with the screen off: it turns on, black, while it still can. */
    private val unplugged = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (screen.lit) return
            dark(true)
            screen.on()
        }
    }

    private val saved by lazy { getSharedPreferences("nexus", MODE_PRIVATE) }

    /** The name by which the PCs know this phone. */
    private val me by lazy {
        saved.getString("me", null) ?: newId().also { saved.edit().putString("me", it).apply() }
    }

    override fun attachBaseContext(base: Context) = super.attachBaseContext(base.inPcLanguage())

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        net = Net(applicationContext, me)
        net.stayHome()
        screen = Screen(this)
        update = Update(applicationContext)
        ear = Ear(this) { heard -> web.evaluateJavascript("window.nexusHeard?.($heard)", null) }
        root = FrameLayout(this).apply { setBackgroundColor(Look.BG) }
        off = offPage()
        list = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(28), dp(20), dp(28), dp(20))
        }
        listPage = ScrollView(this).apply {
            setBackgroundColor(Look.BG)
            isClickable = true
            addView(list)
            visibility = View.GONE
        }
        panel = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(28), dp(16), dp(28), dp(20))
            setBackgroundColor(Look.S2)
            isClickable = true
            visibility = View.GONE
        }
        newWeb()
        dot = View(this).apply {
            background = shape(Look.GOLD)
            contentDescription = getString(R.string.update_ready)
            visibility = View.GONE
        }
        root.addView(dot, FrameLayout.LayoutParams(dp(8), dp(8), Gravity.TOP or Gravity.END).apply { setMargins(0, dp(5), dp(5), 0) })
        root.addView(off, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        root.addView(listPage, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        root.addView(panel, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.TOP))
        veil = View(this).apply {
            setBackgroundColor(Color.BLACK)
            visibility = View.GONE
        }
        root.addView(veil, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        // The whole screen, also under Android's bars when they appear.
        window.setDecorFitsSystemWindows(false)
        setContentView(root)
        // Pinning the app can bring Android's bar back, empty: it isn't seen, but it's there.
        root.setOnApplyWindowInsetsListener { _, insets ->
            if (insets.isVisible(WindowInsets.Type.statusBars()) && hasWindowFocus()) root.post { hideBars() }
            insets
        }
        registerReceiver(unplugged, IntentFilter(Intent.ACTION_POWER_DISCONNECTED))
        window.insetsController?.systemBarsBehavior =
            WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        light(saved.getInt("light", 0))

        pcs = Pc.list(saved.getString("pcs", null))
        val last = pcs.find { it.id == saved.getString("last", null) }
        if (last != null) open(last) else showList()
    }

    override fun onStart() {
        super.onStart()
        shown = true
        aloneSince = 0
        screen.keepOn()
        screen.listen(false)
        Alive.start(this)
        beating?.cancel(false)
        beating = beat.scheduleWithFixedDelay(::check, 0, 5, TimeUnit.SECONDS)
        web.onResume()
        if (listPage.visibility == View.VISIBLE) search()
    }

    override fun onResume() {
        super.onResume()
        // Android accepts it only when the activity is really in front.
        root.postDelayed({
            if (repin && screen.lit && hasWindowFocus() && saved.getBoolean(PIN, false)) pin()
        }, 800)
    }

    override fun onRequestPermissionsResult(code: Int, names: Array<String>, given: IntArray) {
        super.onRequestPermissionsResult(code, names, given)
        val language = asked ?: return
        asked = null
        if (ear.allowed()) ear.listen(language) else ear.fail("permission")
    }

    override fun onStop() {
        super.onStop()
        shown = false
        ear.stop()
        finding?.cancel(true)
        if (!screen.lit) {
            // Screen off, but Nexus is still in front: the page keeps listening to the PC.
            screen.listen(true)
            return
        }
        beating?.cancel(false)
        web.onPause()
        Alive.stop(this)
    }

    override fun onDestroy() {
        super.onDestroy()
        unregisterReceiver(unplugged)
        ear.stop()
        net.leave()
        screen.listen(false)
        Alive.stop(this)
        beat.shutdownNow()
        work.shutdownNow()
        web.destroy()
    }

    override fun onWindowFocusChanged(focus: Boolean) {
        super.onWindowFocusChanged(focus)
        if (focus) hideBars()
    }

    private fun hideBars() = window.insetsController?.hide(WindowInsets.Type.systemBars())

    /** Android's bar, when it stays on screen: it takes every touch on it. Zero when hidden. */
    private fun barHeight() = root.rootWindowInsets?.getInsets(WindowInsets.Type.statusBars())?.top ?: 0

    // Pinning the app

    private val pinned
        get() = getSystemService(ActivityManager::class.java).lockTaskModeState != ActivityManager.LOCK_TASK_MODE_NONE

    /** Android asks for confirmation every time: there is no way around it short of handing it the whole phone. */
    private fun pin() {
        repin = false
        if (pinned) return
        try {
            startLockTask()
        } catch (e: IllegalStateException) {
            android.util.Log.w("nexus", "pinning", e)
        }
    }

    private fun unpin() {
        if (pinned) stopLockTask()
    }

    /** While pinned no other screens open, such as permissions and updates: it's pinned again afterwards. */
    private fun pause() {
        repin = true
        unpin()
    }

    // The page

    @SuppressLint("SetJavaScriptEnabled")
    private fun newWeb() {
        web = WebView(this).apply {
            setBackgroundColor(Look.BG)
            overScrollMode = View.OVER_SCROLL_NEVER
            isVerticalScrollBarEnabled = false
            isHorizontalScrollBarEnabled = false
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            settings.mediaPlaybackRequiresUserGesture = false
            settings.allowContentAccess = false
            settings.textZoom = 100
            addJavascriptInterface(Bridge(), "NexusApp")
            // It must hear the PC even with the screen off.
            setRendererPriorityPolicy(WebView.RENDERER_PRIORITY_IMPORTANT, false)
            webViewClient = Client()
        }
        root.addView(web, 0, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
    }

    /** What the dashboard can ask the app (`ui/src/link.svelte.ts`). */
    private inner class Bridge {
        @JavascriptInterface
        fun screen(on: Boolean) = runOnUiThread {
            rescued = 0
            if (on) {
                dark(false)
                screen.on()
            } else turnOff()
        }

        /** The PC turned its screens off, or on again. */
        @JavascriptInterface
        fun rest(on: Boolean) = runOnUiThread {
            if (on) {
                dark(true)
                resting = true
            } else if (resting) dark(false)
        }

        @JavascriptInterface
        fun device() = me

        @JavascriptInterface
        fun name(): String =
            Settings.Global.getString(contentResolver, Settings.Global.DEVICE_NAME) ?: android.os.Build.MODEL

        /** The dashboard's language: the app follows it. */
        @JavascriptInterface
        fun language(language: String) = runOnUiThread {
            if (language !in listOf("en", "it") || language == saved.getString("language", null)) return@runOnUiThread
            val same = language == resources.configuration.locales[0].language
            saved.edit().putString("language", language).apply()
            if (!same) recreate()
        }

        /** A question for the AI: only right after a touch, a page can't listen when it wants. */
        @JavascriptInterface
        fun listen(language: String) = runOnUiThread {
            if (!shown || SystemClock.uptimeMillis() - touched > 2000) return@runOnUiThread
            if (ear.allowed()) return@runOnUiThread ear.listen(language)
            asked = language
            pause()
            requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), 1)
        }

        /** To dictate: only while a finger is on the glass. It ends when it lifts, even if the page doesn't say so. */
        @JavascriptInterface
        fun dictate(language: String) = runOnUiThread {
            if (!shown || !finger) return@runOnUiThread ear.fail("short")
            if (ear.allowed()) return@runOnUiThread ear.listen(language, held = true)
            ear.fail("allow")
            pause()
            requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), 1)
        }

        /** `true`: what was heard so far is enough. */
        @JavascriptInterface
        fun hush(enough: Boolean) = runOnUiThread {
            asked = null
            if (enough) ear.enough() else ear.stop()
        }

        /** Signs only this: a page can't get whatever it wants signed. */
        @JavascriptInterface
        fun enter(nonce: String): String {
            val key = current?.key ?: return ""
            return if (NONCE.matches(nonce)) sign(key, "enter:$nonce") else ""
        }

        /** A text, a link or a file from the PC. */
        @JavascriptInterface
        fun take(what: String) = runOnUiThread {
            val from = loaded ?: return@runOnUiThread
            Gift.read(what)?.let { got(from, it) }
        }

        /** The PC approved the phone. */
        @JavascriptInterface
        fun key(key: String) = runOnUiThread {
            val pc = current?.takeIf { it.origin == loaded && NONCE.matches(key) } ?: return@runOnUiThread
            pcs = pcs.map { if (it.id == pc.id) it.copy(key = key) else it }
            current = pcs.first { it.id == pc.id }
            save()
        }
    }

    private inner class Client : WebViewClient() {
        private var failed = false

        /** The dashboard stays on its PC: no other sites. */
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) =
            request.url.toString().let { it != current?.origin && !it.startsWith("${current?.origin}/") }

        override fun onPageStarted(view: WebView, url: String, icon: android.graphics.Bitmap?) {
            failed = false
        }

        override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
            if (!request.isForMainFrame) return
            failed = true
            loaded = null
            if (view === web) showOff()
        }

        override fun onPageFinished(view: WebView, url: String) {
            val origin = current?.origin
            if (failed || view !== web || origin == null || !url.startsWith("$origin/")) return
            loaded = origin
            missed = 0
            showDeck()
        }

        /** Android may close the page's engine when memory is short: another one is opened. */
        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            root.removeView(view)
            view.destroy()
            if (view === web && !isDestroyed) {
                loaded = null
                newWeb()
                current?.let { web.loadUrl("${it.origin}/") }
            }
            return true
        }
    }

    private fun open(pc: Pc) {
        pcs = if (pcs.any { it.id == pc.id }) pcs.map { if (it.id == pc.id) pc else it } else pcs + pc
        val now = pcs.first { it.id == pc.id }
        val same = now.origin == loaded
        current = now
        missed = 0
        wakeUntil = 0
        save()
        closePanel()
        if (same) return showDeck()
        loaded = null
        showOff()
        web.loadUrl("${now.origin}/")
    }

    private fun save() {
        saved.edit()
            .putString("pcs", JSONArray(pcs.map(Pc::toJson)).toString())
            .putString("last", current?.id)
            .apply()
    }

    // Is the PC still there?

    /** Every five seconds, off the UI thread. */
    private fun check() {
        val pc = current ?: return
        var seen = net.check(pc)
        // It may have changed address: it's searched on the whole network.
        if (seen == null) net.find(listOf(pc), 1000) { if (it.answersFor(pc)) seen = it }
        // An earlier Nexus, which can't answer the search, is running all the same.
        val alive = seen != null || try {
            Socket().use { it.connect(InetSocketAddress(pc.ip, pc.port), 1000) }
            true
        } catch (_: java.io.IOException) {
            false
        }
        // One signal can get lost, or find the Wi-Fi or the router not ready yet.
        val again = !alive && wakeUntil - System.currentTimeMillis() > WAKE_WAIT - WAKE_AGAIN
        val sent = again && net.wake(pc)
        runOnUiThread {
            if (current?.id != pc.id || isDestroyed) return@runOnUiThread
            if (again) stuck = !sent
            heard(seen, alive)
        }
    }

    private fun heard(seen: Seen?, alive: Boolean) {
        if (seen != null) {
            val fresh = pcs.updated(seen)
            if (fresh != pcs) {
                pcs = fresh
                current = pcs.first { it.id == seen.pc.id }
                save()
            }
        }
        // If Android's gesture then removes it, it's put back on returning to the app.
        if (pinned) repin = true
        val pc = current ?: return
        if (alive) {
            missed = 0
            if (barHeight() > 0 && hasWindowFocus()) hideBars()
            // It's on: if it's turned off right away, it must stay off.
            wakeUntil = 0
            aloneSince = 0
            val brief = rescued > 0 && System.currentTimeMillis() - rescued < BRIEF
            rescued = 0
            if (alone) dark(false)
            // It was off on purpose, and the PC was missing only for a moment.
            if (brief && veil.visibility != View.VISIBLE) turnOff()
            if (loaded == pc.origin) showDeck()
            // If it's already loading, don't start over.
            else if (web.progress == 100 || web.url?.startsWith("${pc.origin}/") != true) web.loadUrl("${pc.origin}/")
            return
        }
        missed++
        // A Nexus restart takes a few seconds: that's not a PC that is off.
        if (missed < 2) return
        showOff()
        val now = System.currentTimeMillis()
        if (aloneSince == 0L) aloneSince = now
        if (!screen.lit) {
            if (now - aloneSince > RESCUE) {
                rescued = now
                dark(true)
                alone = true
                screen.on()
            }
        } else if (shown && now - aloneSince > ALONE && now > wakeUntil && listPage.visibility != View.VISIBLE && wants(SLEEP)) {
            dark(true)
            alone = true
        }
    }

    /** Any tap removes it. */
    private fun dark(on: Boolean) {
        alone = false
        resting = false
        veil.visibility = if (on) View.VISIBLE else View.GONE
        light(saved.getInt("light", 0))
    }

    private fun turnOff() {
        // On battery, while off it would no longer hear the PC: black, so a tap is enough.
        if (!screen.plugged()) return dark(true)
        if (screen.off()) return
        val how = getString(R.string.how_screen_off)
        Toast.makeText(this, how, Toast.LENGTH_LONG).show()
    }

    private val version by lazy { packageManager.getPackageInfo(packageName, 0).longVersionCode }

    /** Only on request: at every version Google Play Protect shows a warning, which would cover the dashboard. */
    private fun updateNow(pc: Pc) {
        if (updating) return
        updating = true
        pause()
        work.execute {
            val why = try {
                update.install(pc)
                null
            } catch (e: Exception) {
                android.util.Log.w("nexus", "update", e)
                getString(R.string.update_no_answer)
            }
            runOnUiThread {
                updating = false
                if (why != null) Toast.makeText(this, why, Toast.LENGTH_LONG).show()
            }
        }
    }

    private fun wants(what: String) = saved.getBoolean(what, true)

    // The screens

    private fun showDeck() {
        wakeUntil = 0
        off.visibility = View.GONE
        web.visibility = View.VISIBLE
        // Swiping from the top edge shows the button that installs it.
        dot.visibility = if ((current?.app ?: 0) > version) View.VISIBLE else View.GONE
    }

    private fun offPage() = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        gravity = Gravity.CENTER
        setBackgroundColor(Look.BG)
        isClickable = true
        visibility = View.GONE
        put(TextClock(context).apply {
            format24Hour = "HH:mm"
            format12Hour = "HH:mm"
            textSize = 84f
            setTextColor(Look.TEXT)
            includeFontPadding = false
        })
        offText = text("", 16f, Look.DIM).apply { gravity = Gravity.CENTER }
        put(offText, top = 8)
        offButton = button(getString(R.string.turn_on_pc), main = true, tap = ::wake).apply {
            textSize = 18f
            minHeight = dp(64)
            minWidth = dp(260)
        }
        put(offButton, top = 20)
        put(button(getString(R.string.other_pcs), tap = ::showList).apply { background = null; setTextColor(Look.DIM) }, top = 6)
    }

    private fun showOff() {
        val pc = current ?: return
        web.visibility = View.INVISIBLE
        off.visibility = View.VISIBLE
        val waking = System.currentTimeMillis() < wakeUntil
        val connecting = missed < 2 && loaded == null && !waking
        offText.text = when {
            waking && stuck -> getString(R.string.no_wifi)
            waking -> getString(R.string.signal_sent, pc.name)
            wakeUntil > 0 -> getString(R.string.no_wake, pc.name)
            connecting -> getString(R.string.connecting, pc.name)
            pc.mac == null -> getString(R.string.off_unknown, pc.name)
            else -> getString(R.string.off, pc.name)
        }
        offButton.text = if (waking) getString(R.string.turning_on) else getString(R.string.turn_on_pc)
        offButton.visibility = if (pc.mac == null || connecting) View.INVISIBLE else View.VISIBLE
    }

    private fun wake() {
        val pc = current ?: return
        work.execute {
            val sent = net.wake(pc)
            runOnUiThread {
                if (current?.id != pc.id || isDestroyed) return@runOnUiThread
                stuck = !sent
                wakeUntil = System.currentTimeMillis() + WAKE_WAIT
                showOff()
            }
        }
    }

    private fun showList() {
        closePanel()
        listPage.visibility = View.VISIBLE
        drawList()
        search()
    }

    private fun search() {
        finding?.cancel(true)
        finding = work.submit {
            while (!Thread.currentThread().isInterrupted) {
                val (good, bad) = Pair(HashSet<String>(), HashSet<String>())
                net.find(pcs + listOfNotNull(typed), 1500) { seen ->
                    val pc = seen.pc
                    val fine = pcs.none { it.id == pc.id && !seen.answersFor(it) }
                    if ((if (fine) good else bad).add(pc.id)) runOnUiThread {
                        val now = if (fine) pcs.updated(seen).find { it.id == pc.id } ?: pc else pc
                        if ((if (fine) here else odd).put(pc.id, now) != now) drawList()
                    }
                }
                runOnUiThread { if (here.keys.retainAll(good) or odd.keys.retainAll(bad)) drawList() }
                try {
                    Thread.sleep(2000)
                } catch (_: InterruptedException) {
                    return@submit
                }
            }
        }
    }

    private fun closeList() {
        finding?.cancel(true)
        finding = null
        listPage.visibility = View.GONE
    }

    private fun drawList() {
        list.removeAllViews()
        val title = text(getString(R.string.your_pcs), 20f, bold = true)
        list.addView(LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = dp(48)
            put(title, weight = 1f)
            if (current != null) put(button(getString(R.string.close), tap = ::closeList))
        })
        val fresh = here.values.filter { new -> pcs.none { it.id == new.id } }
        for (pc in pcs) {
            val on = pc.id in here
            row(pc, if (on) getString(R.string.on) else getString(R.string.unreachable), if (on || pc.mac == null) getString(R.string.open) else getString(R.string.turn_on), on) {
                closeList()
                // The key may have arrived after the last search.
                open((here[pc.id] ?: pc).copy(key = pcs.find { it.id == pc.id }?.key))
                if (!on && pc.mac != null) wake()
            }.setOnLongClickListener { forget(pc); true }
        }
        for (pc in fresh) row(pc, getString(R.string.found), getString(R.string.connect), true) {
            closeList()
            open(pc)
        }
        for (pc in odd.values) row(pc, getString(R.string.odd, pc.name), getString(R.string.connect), false) {
            closeList()
            open(pc)
        }
        val hint = if (pcs.isEmpty() && fresh.isEmpty())
            getString(R.string.searching)
        else getString(R.string.searching_more)
        list.put(text(hint, 13f, Look.DIM), top = 14)
        list.put(button(getString(R.string.by_hand), tap = ::askAddress), top = 10)
    }

    /** Some routers keep the phone's questions to themselves: there the address must be written. */
    private fun askAddress() {
        val field = EditText(this).apply {
            hint = "192.168.1.20"
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
            setSingleLine()
        }
        val box = FrameLayout(this).apply {
            setPadding(dp(24), dp(8), dp(24), 0)
            addView(field)
        }
        AlertDialog.Builder(this, android.R.style.Theme_Material_Dialog_Alert)
            .setTitle(getString(R.string.by_hand))
            .setMessage(getString(R.string.by_hand_note))
            .setView(box)
            .setNegativeButton(getString(R.string.cancel), null)
            .setPositiveButton(getString(R.string.connect)) { _, _ -> reach(field.text.toString()) }
            .show()
    }

    /** It answers as if it had been found: a known PC still has to prove who it is. */
    private fun reach(address: String) {
        val (ip, port) = placeOf(address, Net.PORT)
            ?: return Toast.makeText(this, getString(R.string.by_hand_wrong), Toast.LENGTH_LONG).show()
        work.execute {
            val seen = net.at(ip, port, pcs)
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                if (seen == null) return@runOnUiThread Toast.makeText(this, getString(R.string.by_hand_none, ip), Toast.LENGTH_LONG).show()
                typed = seen.pc
                val old = pcs.find { it.id == seen.pc.id }
                if (old == null || seen.answersFor(old)) {
                    pcs = pcs.updated(seen)
                    closeList()
                    open(pcs.find { it.id == seen.pc.id } ?: seen.pc)
                } else {
                    odd[seen.pc.id] = seen.pc
                    drawList()
                }
            }
        }
    }

    private fun row(pc: Pc, state: String, action: String, on: Boolean, tap: () -> Unit): View {
        val names = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            put(text(pc.name, 16f))
            put(text(state, 13f, if (on) Look.BLUE else Look.DIM))
        }
        val row = LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            background = shape(Look.S1)
            setPadding(dp(16), dp(8), dp(12), dp(8))
            put(names, weight = 1f)
            put(button(action, main = pc.id == current?.id || current == null, tap = tap), left = 12)
            setOnClickListener { tap() }
        }
        list.put(row, top = 8, width = MATCH_PARENT)
        return row
    }

    private fun forget(pc: Pc) {
        AlertDialog.Builder(this, android.R.style.Theme_Material_Dialog_Alert)
            .setMessage(getString(R.string.remove_pc, pc.name))
            .setNegativeButton(getString(R.string.cancel), null)
            .setPositiveButton(getString(R.string.remove)) { _, _ ->
                pcs = pcs.filter { it.id != pc.id }
                if (current?.id == pc.id) {
                    current = null
                    loaded = null
                    web.loadUrl("about:blank")
                }
                save()
                drawList()
            }
            .show()
    }

    // The panel that comes down from the top edge

    private var from: MotionEvent? = null

    /** The tap that turns it on must not also press the button underneath. */
    private var waking = false

    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        touched = SystemClock.uptimeMillis()
        finger = event.actionMasked != MotionEvent.ACTION_UP && event.actionMasked != MotionEvent.ACTION_CANCEL
        if (!finger && ear.holding) ear.enough()
        if (waking && event.actionMasked != MotionEvent.ACTION_DOWN) return true
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                from = null
                waking = veil.visibility == View.VISIBLE
                if (waking) {
                    if (resting) web.evaluateJavascript("window.nexusWake?.()", null)
                    dark(false)
                    rescued = 0
                    aloneSince = 0
                    return true
                }
                if (panel.visibility == View.VISIBLE) {
                    if (event.y > panel.bottom) {
                        closePanel()
                        return true
                    }
                } else if (event.y < barHeight() + dp(28) && listPage.visibility != View.VISIBLE && current != null) {
                    from = MotionEvent.obtain(event)
                }
            }
            MotionEvent.ACTION_MOVE -> from?.let {
                val down = event.y - it.y
                if (down > dp(48) && down > 2 * abs(event.x - it.x)) {
                    from = null
                    // The button under the finger must not fire.
                    val stop = MotionEvent.obtain(event).apply { action = MotionEvent.ACTION_CANCEL }
                    super.dispatchTouchEvent(stop)
                    stop.recycle()
                    openPanel()
                    return true
                }
            }
        }
        return super.dispatchTouchEvent(event)
    }

    private fun openPanel() {
        gifts.clear()
        panel.removeAllViews()
        val names = LinearLayout(this)
        pcs.forEachIndexed { i, pc ->
            val now = pc.id == current?.id
            val pick = button(pc.name, border = if (now) Look.GOLD else null) { open(pc) }
            pick.isSelected = now
            names.put(pick, left = if (i > 0) 8 else 0)
        }
        names.put(button(getString(R.string.all_pcs), tap = ::showList), left = 8)
        val scroll = HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = false
            addView(names)
        }
        panel.addView(LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            put(scroll, weight = 1f)
            screen.charge()?.let { put(text(getString(R.string.battery, it)), left = 16) }
        }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        val slide = SeekBar(this).apply {
            max = 100
            min = 1
            progress = saved.getInt("light", 0).takeIf { it > 0 } ?: 60
            minimumHeight = dp(48)
            contentDescription = getString(R.string.brightness)
            setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(bar: SeekBar, value: Int, user: Boolean) {
                    if (user) light(value)
                }
                override fun onStartTrackingTouch(bar: SeekBar) = Unit
                override fun onStopTrackingTouch(bar: SeekBar) =
                    saved.edit().putInt("light", bar.progress).apply()
            })
        }
        panel.addView(LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            put(text(getString(R.string.brightness)))
            put(slide, left = 8, weight = 1f)
            put(button(getString(R.string.like_phone)) {
                saved.edit().remove("light").apply()
                light(0)
                closePanel()
            }, left = 8)
        }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = dp(10) })
        // The same gesture also shows Android's bar: the panel leaves room for it.
        val bar = root.rootWindowInsets?.getInsetsIgnoringVisibility(WindowInsets.Type.statusBars())?.top ?: 0
        panel.setPadding(dp(28), bar + dp(12), dp(28), dp(20))
        val lock = Switch(this).apply {
            text = getString(R.string.pin)
            textSize = 15f
            setTextColor(Look.TEXT)
            switchPadding = dp(12)
            minHeight = dp(48)
            isChecked = pinned
            setOnCheckedChangeListener { _, on ->
                saved.edit().putBoolean(PIN, on).apply()
                closePanel()
                if (on) pin() else {
                    repin = false
                    unpin()
                }
            }
        }
        panel.addView(line(
            button(getString(R.string.dim)) {
                closePanel()
                dark(true)
            },
            button(getString(R.string.settings), tap = ::showSettings),
            *listOfNotNull(current?.takeIf { it.app > version }?.let { pc ->
                button(getString(R.string.update_app), main = true) {
                    closePanel()
                    if (update.allowed) updateNow(pc) else askInstall()
                }
            }).toTypedArray(),
            View(this).apply { layoutParams = LinearLayout.LayoutParams(0, 1, 1f) },
            lock,
            gap = 8,
        ), LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = dp(10) })
        panel.visibility = View.VISIBLE
        panel.translationY = -dp(220).toFloat()
        panel.animate().translationY(0f).setDuration(160).start()
    }

    // What the PC gives

    private class Got(val gift: Gift) {
        var file: Uri? = null
        var failed = false
    }

    private val gifts = ArrayDeque<Got>()

    private fun got(from: String, gift: Gift) {
        if (gifts.any { it.gift.id == gift.id }) return
        val got = Got(gift)
        gifts.addLast(got)
        while (gifts.size > 4) gifts.removeFirst()
        if (gift.kind == "text") copy(gift.text)
        if (gift.kind == "file") work.execute {
            try {
                got.file = Give(applicationContext, me).take(from, gift)
            } catch (e: Exception) {
                android.util.Log.w("nexus", "a file from the PC", e)
                got.failed = true
            }
            runOnUiThread { if (!isDestroyed && got in gifts) showGifts() }
        }
        showGifts()
    }

    private fun copy(words: String) =
        getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Nexus", words))

    private fun showGifts() {
        panel.removeAllViews()
        val bar = root.rootWindowInsets?.getInsetsIgnoringVisibility(WindowInsets.Type.statusBars())?.top ?: 0
        panel.setPadding(dp(28), bar + dp(12), dp(28), dp(16))
        gifts.forEach { got ->
            val gift = got.gift
            val words = when {
                gift.kind == "text" -> getString(R.string.gift_copied, gift.text.replace('\n', ' ').take(120))
                gift.kind == "link" -> gift.text.take(120)
                got.failed -> getString(R.string.gift_failed, gift.name)
                got.file == null -> getString(R.string.gift_coming, gift.name)
                else -> getString(R.string.gift_file, gift.name)
            }
            val said = text(words).apply {
                maxLines = 2
                ellipsize = TextUtils.TruncateAt.END
            }
            panel.addView(LinearLayout(this).apply {
                gravity = Gravity.CENTER_VERTICAL
                minimumHeight = dp(56)
                put(said, weight = 1f)
                if (gift.kind == "link") put(button(getString(R.string.gift_copy)) { copy(gift.text) }, left = 12)
                val open = if (gift.kind == "link") Uri.parse(gift.text) else got.file
                if (open != null) put(button(getString(R.string.open), main = true) { show(open) }, left = 8)
            }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        }
        panel.addView(line(button(getString(R.string.close), tap = ::closePanel)))
        panel.visibility = View.VISIBLE
    }

    private fun show(what: Uri) {
        closePanel()
        pause()
        val open = Intent(Intent.ACTION_VIEW)
        if (what.scheme == "content") open.setDataAndType(what, contentResolver.getType(what)) else open.data = what
        try {
            startActivity(open.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK))
        } catch (_: ActivityNotFoundException) {
            Toast.makeText(this, getString(R.string.gift_no_app), Toast.LENGTH_LONG).show()
        }
    }

    private fun showSettings() {
        val page = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(24), dp(16), dp(24), dp(4))
        }
        fun choice(title: String, about: String, on: Boolean, change: (Boolean) -> Unit) {
            val words = LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                put(text(title))
                put(text(about, 13f, Look.DIM))
            }
            val switch = Switch(this).apply {
                isChecked = on
                contentDescription = title
                setOnCheckedChangeListener { _, now -> change(now) }
            }
            page.put(LinearLayout(this).apply {
                gravity = Gravity.CENTER_VERTICAL
                minimumHeight = dp(60)
                put(words, weight = 1f)
                put(switch, left = 16)
                setOnClickListener { switch.toggle() }
            }, width = MATCH_PARENT)
        }
        closePanel()
        val dialog = AlertDialog.Builder(this, android.R.style.Theme_Material_Dialog_Alert)
            .setView(ScrollView(this).apply { addView(page) })
            .setPositiveButton(getString(R.string.done), null)
            .create()
        choice(getString(R.string.sleep), getString(R.string.sleep_note), wants(SLEEP)) {
            saved.edit().putBoolean(SLEEP, it).apply()
        }
        choice(
            getString(R.string.start),
            getString(R.string.start_note),
            wants(BOOT) && Settings.canDrawOverlays(this),
        ) {
            saved.edit().putBoolean(BOOT, it).apply()
            if (it && !Settings.canDrawOverlays(this)) {
                dialog.dismiss()
                pause()
                startActivity(Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, own))
            }
        }
        choice(
            getString(R.string.screen_off),
            if (screen.needsLock) getString(R.string.screen_off_needed)
            else getString(R.string.screen_off_note),
            screen.canLock,
        ) {
            dialog.dismiss()
            if (it) {
                pause()
                screen.askLock()
            } else screen.dropLock()
        }
        dialog.show()
    }

    private val own get() = Uri.parse("package:$packageName")

    private fun askInstall() {
        pause()
        startActivity(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, own))
    }

    private fun closePanel() {
        panel.visibility = View.GONE
        gifts.clear()
    }

    /** From 1 to 100, only for this app. 0: the phone's own. */
    private fun light(value: Int) {
        window.attributes = window.attributes.apply {
            screenBrightness = if (veil.visibility == View.VISIBLE) 0.001f
            else if (value > 0) value / 100f
            else WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE
        }
    }

    @Deprecated("Still the simplest way on Android 14")
    override fun onBackPressed() {
        when {
            panel.visibility == View.VISIBLE -> closePanel()
            listPage.visibility == View.VISIBLE -> if (current != null) closeList()
            else -> openPanel()
        }
    }

    companion object {
        private val NONCE = Regex("[0-9a-f]{32}")
        const val BOOT = "boot"
        private const val PIN = "pin"

        /** How long a PC may take to turn on and open Nexus. */
        private const val WAKE_WAIT = 150_000L

        /** For how long the signal is repeated: after a power cut the router is slow to come back too. */
        private const val WAKE_AGAIN = 120_000L

        /** How long to wait for a switched-off PC before darkening the screen. */
        private const val ALONE = 120_000L
        private const val SLEEP = "sleep"

        /** Screen off and PC gone: after how long it turns on again, black. */
        private const val RESCUE = 30_000L

        /** How soon the PC must return to find it off as it was. */
        private const val BRIEF = 300_000L
    }
}

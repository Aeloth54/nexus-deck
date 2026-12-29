package deck.nexus

import android.app.Activity
import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.view.Gravity
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowManager
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import java.io.IOException
import java.util.concurrent.Executors
import java.util.concurrent.Future

/** "Share, Nexus" from any app: what is shared goes to the PC. */
class ShareActivity : Activity() {
    private val work = Executors.newSingleThreadExecutor()
    private var going: Future<*>? = null
    private lateinit var page: LinearLayout

    override fun attachBaseContext(base: Context) = super.attachBaseContext(base.inPcLanguage())

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        page = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(24), dp(20), dp(24), dp(20))
            background = shape(Look.S1)
        }
        setContentView(page)
        window.setLayout(minOf(dp(420), resources.displayMetrics.widthPixels - dp(32)), WRAP_CONTENT)
        window.setGravity(Gravity.CENTER)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        val saved = getSharedPreferences("nexus", MODE_PRIVATE)
        val last = saved.getString("last", null)
        val pcs = Pc.list(saved.getString("pcs", null)).filter { it.key != null }.sortedByDescending { it.id == last }
        val me = saved.getString("me", null)
        val files = files()
        val text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString()?.trim().orEmpty()
        when {
            pcs.isEmpty() || me == null -> say(getString(R.string.share_no_pc), main = getString(R.string.open) to {
                startActivity(Intent(this, MainActivity::class.java))
                finish()
            })
            files.isEmpty() && text.isEmpty() -> say(getString(R.string.share_nothing))
            pcs.size == 1 -> send(pcs[0], me, files, text)
            else -> {
                page.removeAllViews()
                page.put(text(getString(R.string.share_where), 17f, bold = true))
                pcs.forEach { pc ->
                    page.put(button(pc.name) { send(pc, me, files, text) }, top = 10, width = MATCH_PARENT)
                }
            }
        }
    }

    override fun onDestroy() {
        super.onDestroy()
        work.shutdownNow()
    }

    /** Only what another app really offers: an address inside this app would give away its keys. */
    private fun files(): List<Uri> {
        @Suppress("DEPRECATION")
        val all = when (intent.action) {
            Intent.ACTION_SEND -> listOfNotNull(intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM))
            Intent.ACTION_SEND_MULTIPLE -> intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM).orEmpty()
            else -> emptyList()
        }
        return all.filterNotNull().filter {
            it.scheme == ContentResolver.SCHEME_CONTENT && it.authority?.startsWith(packageName) != true
        }.take(100)
    }

    private fun say(words: String, main: Pair<String, () -> Unit>? = null) {
        page.removeAllViews()
        page.put(text(words, 16f))
        val close = button(getString(R.string.close)) { finish() }
        page.put(line(*listOfNotNull(main?.let { button(it.first, main = true, tap = it.second) }, close).toTypedArray()), top = 16)
    }

    private fun send(pc: Pc, me: String, files: List<Uri>, words: String) {
        page.removeAllViews()
        val title = text(getString(R.string.share_sending, pc.name), 16f)
        val bar = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply { isIndeterminate = true }
        page.put(title)
        page.put(bar, top = 14, width = MATCH_PARENT)
        page.put(button(getString(R.string.cancel)) { finish() }, top = 14)
        going = work.submit {
            val wrong = try {
                go(find(pc, me), Give(applicationContext, me), files, words, title, bar)
                null
            } catch (e: Give.Refused) {
                when (e.why) {
                    "off" -> getString(R.string.share_off)
                    "stranger" -> getString(R.string.share_stranger, pc.name)
                    "long" -> getString(R.string.share_long)
                    "", "late", "busy", "size", "folder" -> getString(R.string.share_failed, pc.name)
                    else -> e.why
                }
            } catch (_: IOException) {
                getString(R.string.share_failed, pc.name)
            } catch (_: RuntimeException) {
                // The other app took back what it had shared.
                getString(R.string.share_nothing)
            }
            runOnUiThread { if (!isDestroyed) end(wrong) { send(pc, me, files, words) } }
        }
    }

    /** Where the PC is now: its address may have changed since the last time. */
    private fun find(pc: Pc, me: String): Pc {
        val net = Net(applicationContext, me)
        var seen = net.check(pc)
        if (seen == null) net.find(listOf(pc), 1500) { if (it.answersFor(pc)) seen = it }
        return seen?.let { listOf(pc).updated(it).first() } ?: throw IOException("not there")
    }

    private fun go(pc: Pc, give: Give, files: List<Uri>, words: String, title: TextView, bar: ProgressBar) {
        // The words written next to the files go too, and first: if they can't, nothing went twice.
        if (words.isNotEmpty() || files.isEmpty()) give.text(pc, words)
        files.forEachIndexed { at, file ->
            if (files.size > 1) runOnUiThread { title.text = getString(R.string.share_many, at + 1, files.size, pc.name) }
            var last = -1
            give.file(pc, file) { now ->
                if (Thread.interrupted()) throw IOException("canceled")
                if (now != last) runOnUiThread {
                    bar.isIndeterminate = false
                    bar.progress = now
                }
                last = now
            }
        }
    }

    private fun end(wrong: String?, again: () -> Unit) {
        if (wrong != null) return say(wrong, getString(R.string.again) to again)
        page.removeAllViews()
        page.put(text(getString(R.string.share_done), 17f, Look.GOLD, bold = true))
        page.postDelayed(::finish, 1100)
    }
}

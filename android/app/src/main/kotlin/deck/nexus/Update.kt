package deck.nexus

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import android.provider.Settings
import android.widget.Toast
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.HttpURLConnection
import java.net.URL

/**
 * The new version of the app comes from the PC, which keeps it inside Nexus. Android accepts it
 * only if it's signed like this one: another computer on the network can't slip in its own.
 */
class Update(private val context: Context) {
    val allowed get() = context.packageManager.canRequestPackageInstalls()

    /** It blocks. Android may then ask for confirmation. */
    fun install(pc: Pc) {
        val installer = context.packageManager.packageInstaller
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
        params.setAppPackageName(context.packageName)
        if (Build.VERSION.SDK_INT >= 31)
            params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
        val id = installer.createSession(params)
        try {
            installer.openSession(id).use { session ->
                session.openWrite("nexus.apk", 0, -1).use { out ->
                    val from = URL("${pc.origin}/app/nexus.apk").openConnection() as HttpURLConnection
                    from.connectTimeout = 5000
                    from.readTimeout = 15000
                    try {
                        if (from.responseCode != 200) throw IOException("answer ${from.responseCode}")
                        from.inputStream.use { copy(it, out) }
                    } finally {
                        from.disconnect()
                    }
                    session.fsync(out)
                }
                val done = Intent(context, Installed::class.java)
                val flags = PendingIntent.FLAG_UPDATE_CURRENT or
                    if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0
                session.commit(PendingIntent.getBroadcast(context, id, done, flags).intentSender)
            }
        } catch (e: Exception) {
            installer.abandonSession(id)
            throw e
        }
    }

    private fun copy(from: InputStream, to: OutputStream) {
        val buffer = ByteArray(64 * 1024)
        var total = 0L
        while (true) {
            val size = from.read(buffer)
            if (size < 0) return
            total += size
            if (total > MAX) throw IOException("too large")
            to.write(buffer, 0, size)
        }
    }

    private companion object {
        /** The app is a few megabytes: anything bigger isn't it, and would fill the phone. */
        const val MAX = 50L * 1024 * 1024
    }
}

/** How the installation went. If it succeeded, this version is already gone. */
class Installed : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_SUCCESS -> Unit
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                @Suppress("DEPRECATION")
                val confirm = intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT)
                if (confirm != null) context.startActivity(confirm.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            }
            else -> Toast.makeText(context, context.inPcLanguage().getString(R.string.update_failed), Toast.LENGTH_LONG).show()
        }
    }
}

/** The phone has turned on, or the app has just been updated: back to the front. */
class Start : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val boot = intent.action == Intent.ACTION_BOOT_COMPLETED
        if (!boot && intent.action != Intent.ACTION_MY_PACKAGE_REPLACED) return
        val saved = context.getSharedPreferences("nexus", Context.MODE_PRIVATE)
        if (boot && !saved.getBoolean(MainActivity.BOOT, true)) return
        // Without this permission Android won't let a screen open by itself.
        if (!Settings.canDrawOverlays(context)) return
        context.startActivity(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }
}

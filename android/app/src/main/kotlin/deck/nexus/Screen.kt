package deck.nexus

import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.app.admin.DeviceAdminReceiver
import android.app.admin.DevicePolicyManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.wifi.WifiManager
import android.os.BatteryManager
import android.os.PowerManager
import android.provider.Settings
import android.view.WindowManager

/** The permission to turn off the screen at once: the user gives it in the app's Settings. */
class Admin : DeviceAdminReceiver()

/** The phone's screen: keeping it on, turning it off, turning it on again. */
class Screen(private val activity: Activity) {
    private val power = activity.getSystemService(PowerManager::class.java)
    private val policy = activity.getSystemService(DevicePolicyManager::class.java)
    private val admin = ComponentName(activity, Admin::class.java)

    val lit get() = power.isInteractive
    val canLock get() = policy.isAdminActive(admin)

    // With the screen off the phone would fall asleep, and the command to turn on would not arrive.
    private val cpu = power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "nexus:listen").apply {
        setReferenceCounted(false)
    }

    @Suppress("DEPRECATION")
    private val wifi = activity.applicationContext.getSystemService(WifiManager::class.java)
        .createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "nexus:listen").apply { setReferenceCounted(false) }

    fun keepOn() = activity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)

    /** With “Stay awake” in the developer options, a charging phone never turns off by itself. */
    val needsLock
        get() = !canLock && Settings.Global.getInt(activity.contentResolver, Settings.Global.STAY_ON_WHILE_PLUGGED_IN, 0) != 0

    /**
     * Without the permission it only stops keeping it on: it turns off after the time set on the
     * phone. `false`: here it can't be done without the permission.
     */
    fun off(): Boolean {
        if (needsLock) return false
        activity.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        if (canLock) policy.lockNow()
        return true
    }

    fun on() {
        keepOn()
        // Old, but it's the only way that asks for no other permissions.
        @Suppress("DEPRECATION")
        val flags = PowerManager.SCREEN_BRIGHT_WAKE_LOCK or PowerManager.ACQUIRE_CAUSES_WAKEUP
        power.newWakeLock(flags, "nexus:wake").acquire(3000)
    }

    /** It keeps listening with the screen off, but only while charging: it would drain the battery. */
    fun listen(on: Boolean) {
        if (on && plugged()) {
            cpu.acquire()
            wifi.acquire()
        } else {
            if (cpu.isHeld) cpu.release()
            if (wifi.isHeld) wifi.release()
        }
    }

    private fun battery() = activity.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))

    fun plugged() = battery()?.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) != 0

    /** How charged the phone is, from 0 to 100. */
    fun charge(): Int? {
        val now = battery() ?: return null
        val level = now.getIntExtra(BatteryManager.EXTRA_LEVEL, -1)
        val full = now.getIntExtra(BatteryManager.EXTRA_SCALE, 100)
        return if (level < 0 || full <= 0) null else level * 100 / full
    }

    fun askLock() = activity.startActivity(
        Intent(DevicePolicyManager.ACTION_ADD_DEVICE_ADMIN)
            .putExtra(DevicePolicyManager.EXTRA_DEVICE_ADMIN, admin)
            .putExtra(
                DevicePolicyManager.EXTRA_ADD_EXPLANATION,
                activity.getString(R.string.admin_ask),
            ),
    )

    fun dropLock() = policy.removeActiveAdmin(admin)
}

/** Tells Android not to close the app while the screen is off. */
class Alive : Service() {
    override fun attachBaseContext(base: Context) = super.attachBaseContext(base.inPcLanguage())

    override fun onBind(intent: Intent?) = null

    override fun onStartCommand(intent: Intent?, flags: Int, id: Int): Int {
        val channel = NotificationChannel("alive", getString(R.string.listening), NotificationManager.IMPORTANCE_MIN)
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        val note = Notification.Builder(this, "alive")
            .setSmallIcon(R.drawable.dot)
            .setContentTitle(getString(R.string.connected))
            .build()
        startForeground(1, note)
        return START_NOT_STICKY
    }

    companion object {
        fun start(context: Context) {
            context.startForegroundService(Intent(context, Alive::class.java))
        }

        fun stop(context: Context) {
            context.stopService(Intent(context, Alive::class.java))
        }
    }
}

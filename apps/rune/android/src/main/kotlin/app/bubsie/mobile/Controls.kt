package app.bubsie.mobile

import android.app.Application
import android.app.KeyguardManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import dev.rune.RuneView
import java.lang.ref.WeakReference
import org.json.JSONObject

internal object Controls {
    private const val CHANNEL = "ongoing_care_timers"
    private val screen = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            render(intent.action == Intent.ACTION_SCREEN_OFF || locked())
        }
    }

    private fun locked() = app.getSystemService(KeyguardManager::class.java).isKeyguardLocked
    private val main = Handler(Looper.getMainLooper())
    @Volatile private var resumed = false
    private var activity = WeakReference<BubsieActivity>(null)
    // Owned by the application, never constructed with an Activity context.
    @android.annotation.SuppressLint("StaticFieldLeak")
    private var background: RuneView? = null
    private val release = Runnable {
        if (pending.isEmpty() && listeners.isEmpty() && background != null) {
            generation++
            background?.onDestroy()
            background = null
            snapshot = null
        }
    }

    fun releaseWhenIdle() {
        main.removeCallbacks(release)
        if (background != null && pending.isEmpty() && listeners.isEmpty()) {
            main.postDelayed(release, 60_000)
        }
    }
    lateinit var app: Application
    private var snapshot: String? = null
    private val pending = mutableMapOf<String, () -> Unit>()
    private var generation = 0
    val listeners = mutableSetOf<CareTile>()
    var state = JSONObject()
        private set

    private external fun bind()
    private external fun send(command: String)
    private external fun timersAllowed(allowed: Boolean)

    private fun init(context: Context) {
        generation++
        if (!::app.isInitialized) {
            app = context.applicationContext as Application
            app.registerReceiver(screen, IntentFilter().apply {
                addAction(Intent.ACTION_SCREEN_OFF)
                addAction(Intent.ACTION_SCREEN_ON)
                addAction(Intent.ACTION_USER_PRESENT)
            })
        }
        System.loadLibrary("bubsie")
        bind()
        app.getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL, "Care timers", NotificationManager.IMPORTANCE_DEFAULT).apply { setSound(null, null) }
        )
        reportPermission()
    }

    // Android can block the whole app or only this channel.
    fun reportPermission() {
        val manager = app.getSystemService(NotificationManager::class.java)
        val channel = manager.getNotificationChannel(CHANNEL)
        timersAllowed(
            manager.areNotificationsEnabled() && channel?.importance != NotificationManager.IMPORTANCE_NONE
        )
    }

    fun attach(host: BubsieActivity) {
        resumed = false
        init(host)
        background?.onDestroy()
        background = null
        activity = WeakReference(host)
        snapshot = null
    }

    fun detach(host: BubsieActivity) {
        if (activity.get() === host) {
            generation++
            resumed = false
            activity.clear()
            snapshot = null
            if (pending.isNotEmpty() || listeners.isNotEmpty()) main.post { ensure(app) }
        }
    }

    // A cold broadcast needs the same Rune setup, vault and workers as the app.
    fun ensure(context: Context) {
        if (activity.get() == null && background == null) {
            init(context)
            background = RuneView(app, "bubsie")
        }
    }

    private fun jobId(command: String) = command.hashCode() and Int.MAX_VALUE

    fun waiting(context: Context, command: String) =
        context.getSystemService(JobScheduler::class.java).getPendingJob(jobId(command)) != null

    fun dispatch(context: Context, command: String) {
        val extras = PersistableBundle().apply { putString("command", command) }
        val job = JobInfo.Builder(jobId(command), ComponentName(context, TimerJob::class.java))
            .setExtras(extras)
            .apply {
                if (Build.VERSION.SDK_INT >= 31) setExpedited(true)
                else setOverrideDeadline(0)
            }
        val scheduler = context.getSystemService(JobScheduler::class.java)
        if (scheduler.schedule(job.build()) == JobScheduler.RESULT_FAILURE && Build.VERSION.SDK_INT >= 31) {
            scheduler.schedule(job.setExpedited(false).setOverrideDeadline(0).build())
        }
    }

    fun forget(context: Context) {
        val scheduler = context.getSystemService(JobScheduler::class.java)
        for (job in scheduler.allPendingJobs) {
            if (job.extras.getString("command") !in listOf(null, "refresh")) scheduler.cancel(job.id)
        }
    }

    fun start(context: Context, command: String, done: () -> Unit) {
        ensure(context)
        pending[command] = done
        if (snapshot != null) send(command)
    }

    fun stop(command: String) {
        pending.remove(command)
        releaseWhenIdle()
    }

    fun setResumed(host: BubsieActivity, value: Boolean) {
        if (activity.get() === host) resumed = value
    }

    // Both hosts publish. Only a resumed Activity can consume a widget action.
    @JvmStatic fun exchangeWidget(snapshot: String, allowCommands: Boolean): String? =
        CareWidget.exchange(app, snapshot, allowCommands && resumed)

    @JvmStatic fun update(data: String) {
        val host = generation
        main.post {
            if (host != generation) return@post
            val next = JSONObject(data)
            if (next.has("account")) TimerStarterWidget.account(app, next.string("account"))
            val receipts = next.getJSONArray("receipts")
            for (i in 0 until receipts.length()) {
                val receipt = receipts.getJSONArray(i)
                val command = receipt.getString(0)
                if (command != "replay") pending.remove(command)?.invoke()
                TimerStarterWidget.answered(app, command, receipt.getBoolean(1))
            }
            ReplayJob.update(app, next.getBoolean("replayPending"))
            if (receipts.length() > 0) releaseWhenIdle()
            next.remove("receipts")
            val value = next.toString()
            if (value == snapshot) return@post
            val first = snapshot == null
            snapshot = value
            state = next
            render()
            if (first) pending.keys.forEach { send(it) }
        }
    }

    fun render(redact: Boolean = locked()) {
        // Keep the last presentation available for lock changes after Rune goes idle.
        // Commands still wait for a fresh snapshot from the next Rune instance.
        if (snapshot == null && !state.has("timers")) return
        if (snapshot != null) listeners.forEach { it.refresh() }
        val manager = app.getSystemService(NotificationManager::class.java)
        val timers = state.optJSONObject("timers") ?: JSONObject()
        for (posted in manager.activeNotifications) {
            if (posted.notification.channelId == CHANNEL && !timers.has(posted.tag ?: "")) {
                manager.cancel(posted.tag, posted.id)
            }
        }
        if (!manager.areNotificationsEnabled()) return
        val hide = redact && !state.optBoolean("lockScreenDetails")
        for (tag in timers.keys()) {
            manager.notify(tag, 1, notification(timers.getJSONObject(tag), hide))
        }
    }

    private fun notification(event: JSONObject, redacted: Boolean): Notification {
        val paused = !event.isNull("elapsed")
        val builder = Notification.Builder(app, CHANNEL)
            .setSmallIcon(R.drawable.ic_timer)
            .setCategory(if (Build.VERSION.SDK_INT >= 31) Notification.CATEGORY_STOPWATCH else Notification.CATEGORY_STATUS)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setShowWhen(false)
        if (redacted) {
            builder.setContentTitle("Bubsie timer")
            if (state.optBoolean("multiple") || state.getJSONObject("timers").length() > 1) return builder.setContentText("Unlock to manage timers").build()
        } else {
            val side = if (event.isNull("side")) "" else " · " + event.getString("side")
            builder.setContentTitle(event.getString("baby") + " · " + event.getString("title") + side)
                .setVisibility(
                    if (state.optBoolean("lockScreenDetails")) Notification.VISIBILITY_PUBLIC
                    else Notification.VISIBILITY_PRIVATE
                )
                .setPublicVersion(notification(event, true))
            if (paused) builder.setContentText("Paused · " + event.getString("elapsed"))
            else builder.setWhen(event.getLong("start")).setShowWhen(true).setUsesChronometer(true)
        }
        fun action(key: String, label: String) {
            val command = event.getString(key)
            val intent = Intent(app, TimerReceiver::class.java).setAction(command)
            val pending = PendingIntent.getBroadcast(app, 0, intent, PendingIntent.FLAG_IMMUTABLE)
            builder.addAction(Notification.Action.Builder(null, label, pending).build())
        }
        action("finish", "Finish")
        action("toggle", if (paused) "Resume" else "Pause")
        if (!event.isNull("switch")) action("switch", "Switch sides")
        return builder.build()
    }
}

class TimerReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val command = intent.action ?: return
        Controls.dispatch(context, command)
    }
}

// Android reschedules interrupted work. Rune acknowledges after the journal write.
class TimerJob : JobService() {
    override fun onStartJob(params: JobParameters): Boolean {
        val command = params.extras.getString("command") ?: return false
        Controls.start(this, command) { jobFinished(params, false) }
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean {
        params.extras.getString("command")?.let { Controls.stop(it) }
        return true
    }
}

abstract class CareTile(private val kind: String) : TileService() {
    private var command: String? = null
    override fun onStartListening() {
        Controls.ensure(this)
        Controls.listeners.add(this)
        refresh()
    }

    override fun onStopListening() {
        redact()
        Controls.listeners.remove(this)
        Controls.releaseWhenIdle()
    }

    fun refresh() {
        val tile = qsTile ?: return
        val data = Controls.state.optJSONObject(kind)
        val active = data?.has("finish") == true
        command = when {
            active && kind == "sleep" -> data?.getString("finish")?.let { "selected/$it" }
            active -> null
            else -> data?.optString("create")
        }
        if (isLocked) return redact()
        tile.label = when (kind) {
            "sleep" -> if (active) "Stop sleep" else "Start sleep"
            "feed" -> if (active) "Feeding" else "Start feed"
            else -> "Wet diaper"
        }
        tile.state = when {
            data == null -> Tile.STATE_UNAVAILABLE
            active -> Tile.STATE_ACTIVE
            else -> Tile.STATE_INACTIVE
        }
        val baby = Controls.state.optString("baby")
        if (Build.VERSION.SDK_INT >= 29) {
            tile.subtitle = baby
        } else if (baby.isNotEmpty()) {
            tile.label = "${tile.label} · $baby"
        }
        tile.updateTile()
    }

    // System UI can reuse the last published tile before rebinding.
    private fun redact() {
        val tile = qsTile ?: return
        tile.label = when (kind) {
            "sleep" -> "Sleep"
            "feed" -> "Feed"
            else -> "Diaper"
        }
        tile.state = Tile.STATE_INACTIVE
        if (Build.VERSION.SDK_INT >= 29) tile.subtitle = if (isLocked) "Unlock" else ""
        tile.updateTile()
    }

    override fun onClick() {
        if (isLocked) {
            unlockAndRun { refresh() }
            return
        }
        command?.let { Controls.dispatch(this, it) }
    }
}

class SleepTile : CareTile("sleep")
class FeedTile : CareTile("feed")
class DiaperTile : CareTile("diaper")

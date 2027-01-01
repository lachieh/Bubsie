package app.bubsie.mobile

import android.content.Context
import android.os.Handler
import android.os.Looper
import androidx.core.content.edit
import com.google.firebase.FirebaseApp
import com.google.firebase.FirebaseOptions
import com.google.firebase.installations.FirebaseInstallations
import com.google.firebase.messaging.FirebaseMessaging
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import org.json.JSONObject
import java.util.UUID

// Firebase Messaging uses the default FirebaseApp. Serialize project changes on
// the main thread and discard callbacks from a previous account or installation.
internal object TimerMessaging {
    private var app: FirebaseApp? = null
    private var stopping = false
    private var desired = JSONObject()
    private fun prefs(context: Context) = context.getSharedPreferences("timer-fcm", Context.MODE_PRIVATE)

    fun sync(context: Context, state: JSONObject, renew: Boolean) {
        desired = state
        if (stopping || state.optBoolean("deliveryPending")) return
        val project = state.optJSONObject("firebase")
        val scope = state.string("pushScope")?.takeIf { project != null }
        val saved = prefs(context)
        val previous = saved.getString("scope", null)
        val same = previous == scope && saved.getString("project", null) == project?.toString()
        if (previous != null && !same) {
            // Revoke the wake capability synchronously, even if offline.
            saved.edit { clear() }
            if (state.string("account") != null) Controls.push("off")
            val old = app
            app = null
            if (old != null) {
                stopping = true
                FirebaseMessaging.getInstance().unregister().addOnCompleteListener {
                    old.delete()
                    stopping = false
                    sync(context, desired, true)
                }
                return
            }
        }
        if (scope == null || project == null || (same && !renew && app != null)) return
        val id = project.getString("appId")
        val sender = id.split(':').getOrNull(1)
        if (sender.isNullOrEmpty()) {
            Controls.push("failed")
            return
        }
        val topic = saved.getString("topic", null) ?: UUID.randomUUID().toString()
        try {
            if (app == null) {
                val options = FirebaseOptions.Builder()
                    .setApplicationId(id)
                    .setGcmSenderId(sender)
                    .setProjectId(project.getString("projectId"))
                    .setApiKey(project.getString("apiKey"))
                    .build()
                app = FirebaseApp.initializeApp(context, options)
            }
            saved.edit {
                putString("scope", scope)
                putString("project", project.toString())
                putString("sender", sender)
                putString("topic", topic)
            }
            FirebaseMessaging.getInstance().register().addOnFailureListener {
                if (saved.getString("topic", null) == topic) Controls.push("failed")
            }
        } catch (_: RuntimeException) {
            Controls.push("failed")
        }
    }

    fun registered(context: Context, fid: String) {
        val current = app ?: return
        val saved = prefs(context)
        val topic = saved.getString("topic", null) ?: return
        FirebaseInstallations.getInstance(current).id.addOnCompleteListener { result ->
            if (current !== app || topic != saved.getString("topic", null)) return@addOnCompleteListener
            if (!result.isSuccessful) {
                Controls.push("failed")
                return@addOnCompleteListener
            }
            if (fid != result.result) return@addOnCompleteListener
            val body = JSONObject().put("scope", saved.getString("scope", null))
                .put("appId", current.options.applicationId).put("fid", fid).put("topic", topic)
            Controls.push(body.toString())
        }
    }

    fun accepts(context: Context, sender: String?, data: Map<String, String>): Boolean {
        val saved = prefs(context)
        return saved.contains("scope") && sender != null &&
            sender == saved.getString("sender", null) && data.size == 1 &&
            data["sync"]?.let { it == saved.getString("topic", null) } == true
    }
}

class TimerMessagingService : FirebaseMessagingService() {
    override fun onRegistered(installationId: String) {
        Handler(Looper.getMainLooper()).post {
            TimerMessaging.registered(applicationContext, installationId)
        }
    }

    override fun onMessageReceived(message: RemoteMessage) {
        if (TimerMessaging.accepts(this, message.from, message.data)) {
            Controls.dispatch(this, TimerPush.WAKE)
        }
    }
}

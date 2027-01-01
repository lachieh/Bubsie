package app.bubsie.mobile

import android.content.Context
import androidx.core.content.edit
import org.json.JSONObject
import org.unifiedpush.android.connector.FailedReason
import org.unifiedpush.android.connector.PushService
import org.unifiedpush.android.connector.UnifiedPush
import org.unifiedpush.android.connector.data.PushEndpoint
import org.unifiedpush.android.connector.data.PushMessage
import java.util.UUID

// The connector owns the keys. Only a random instance name and the account
// scope survive process death here. A hint is never a command or a timer.
internal object TimerPush {
    const val WAKE = "timer-wake"
    private const val NTFY = "io.heckel.ntfy"
    private val topic = Regex("up[A-Za-z0-9]{12}")
    private fun prefs(context: Context) = context.getSharedPreferences("timer-push", Context.MODE_PRIVATE)
    fun current(context: Context, instance: String) =
        instance.isNotEmpty() && prefs(context).getString("instance", null) == instance

    fun sync(context: Context, state: JSONObject, first: Boolean) {
        if (state.optBoolean("deliveryPending")) {
            TimerMessaging.sync(context, state, first)
            return
        }
        val saved = prefs(context)
        val previous = saved.getString("instance", null)
        val firebase = state.optJSONObject("firebase")
        val scope = state.string("pushScope")?.takeIf { firebase == null }
        val same = scope != null && scope == saved.getString("scope", null)
        if (!same && previous != null) {
            saved.edit { clear() }
            UnifiedPush.unregister(context, previous)
            if (state.string("account") != null) Controls.push("off")
        }
        TimerMessaging.sync(context, state, first)
        if (scope == null || (same && !first)) return
        if (NTFY !in UnifiedPush.getDistributors(context)) {
            Controls.push("missing")
            return
        }
        val instance = if (same && previous != null) previous else UUID.randomUUID().toString()
        saved.edit {
            putString("scope", scope)
            putString("instance", instance)
        }
        UnifiedPush.saveDistributor(context, NTFY)
        UnifiedPush.register(context, instance, "Bubsie timers")
    }

    fun accepts(context: Context, instance: String, message: PushMessage) =
        current(context, instance) && message.decrypted && message.content.contentEquals("sync".toByteArray())

    fun endpoint(context: Context, instance: String, endpoint: PushEndpoint): String? {
        if (!current(context, instance) || endpoint.temporary) return null
        val scope = prefs(context).getString("scope", null) ?: return null
        val origin = scope.substringAfterLast(' ')
        val key = endpoint.pubKeySet ?: return "failed"
        val name = endpoint.url.removePrefix("$origin/").removeSuffix("?up=1")
        if (!topic.matches(name) || endpoint.url != "$origin/$name?up=1") return "server"
        return JSONObject().put("scope", scope).put("topic", name)
            .put("publicKey", key.pubKey).put("auth", key.auth).toString()
    }
}

class TimerPushService : PushService() {
    override fun onNewEndpoint(endpoint: PushEndpoint, instance: String) {
        TimerPush.endpoint(this, instance, endpoint)?.let {
            if (!Controls.push(it)) Controls.dispatch(this, "refresh")
        }
    }

    override fun onMessage(message: PushMessage, instance: String) {
        if (TimerPush.accepts(this, instance, message)) Controls.dispatch(this, TimerPush.WAKE)
    }

    override fun onRegistrationFailed(reason: FailedReason, instance: String) {
        if (TimerPush.current(this, instance)) Controls.push("failed")
    }

    override fun onUnregistered(instance: String) {
        if (TimerPush.current(this, instance)) Controls.push("unregistered")
    }
}

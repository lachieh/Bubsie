package app.bubsie.mobile

import android.app.Application
import android.os.Build
import android.util.Log
import android.widget.Toast
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.json.JSONObject

internal class VoiceApplication : Application(), VoiceHost {
    private val main = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private val registration = Mutex()
    @Volatile private var grant: Selection? = null
    @Volatile var selection: Selection? = null
        private set
    private var dialog: AskDialog? = null
    private var pending: Proposal? = null
    private var generation = 0L
    var createNano: () -> NanoClient = ::Nano
    var enableFunctions: suspend (Boolean) -> Unit = {
        if (Build.VERSION.SDK_INT >= 36) ConnectedCare.setEnabled(this, it)
    }
    val nano by lazy { NanoController(main, getSharedPreferences("voice", MODE_PRIVATE), createNano) }

    override fun nanoSettings(activity: BubsieActivity) =
        NanoSettings(activity, nano, selection?.night == true)

    override fun onCreate() {
        super.onCreate()
        // Android's index outlives this process. A previous session never does.
        revoke()
    }

    override fun show(activity: BubsieActivity) {
        if (!unlocked() || dialog != null) return
        val target = selection
        if (target == null) {
            Toast.makeText(activity, "Sign in and refresh the selected baby’s logs first.", Toast.LENGTH_LONG).show()
            return
        }
        dialog = AskDialog(activity, this, target, nano, activity::openNanoSettings) {
            dialog = null
        }.also { it.show() }
    }

    override fun pause(activity: BubsieActivity, stopped: Boolean) {
        dialog?.takeIf { it.host === activity }?.pause(stopped)
    }

    override fun microphoneResult(activity: BubsieActivity, granted: Boolean) {
        dialog?.takeIf { it.host === activity }?.permission(granted)
    }

    override fun update(snapshot: JSONObject?, on: Boolean) {
        val next = snapshot?.let(::Selection)
        selection = next
        if (grant?.same(next) == false) revoke()
        if (pending?.valid(next) == false) pending = null
        dialog?.updated(next)
        if (!on) nano.stop()
    }

    override fun locked() {
        dialog?.dismiss()
        if (grant != null || registration.isLocked) revoke()
    }

    fun permitted(target: Selection) = target.same(selection) && unlocked()
    fun connectedTo(target: Selection) = target.same(grant) && permitted(target)

    private fun revoke() {
        generation++
        pending = null
        grant = null
        if (Build.VERSION.SDK_INT >= 36) main.launch {
            try {
                registration.withLock { if (grant == null) enableFunctions(false) }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                Log.w("BubsieVoice", "Android kept the functions listed. The app still refuses them.")
            }
        }
    }

    suspend fun setConnected(target: Selection, enabled: Boolean): Boolean {
        if (!enabled) {
            revoke()
            return false
        }
        if (Build.VERSION.SDK_INT < 36 || !permitted(target)) return false
        val attempt = ++generation
        try {
            registration.withLock {
                enableFunctions(true)
                if (generation == attempt && permitted(target)) grant = target
            }
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            return false
        } finally {
            if (attempt == generation && grant == null) revoke()
        }
        return connectedTo(target)
    }

    suspend fun connected(request: Care): String? {
        val target = grant ?: return null
        val active = { grant === target && permitted(target) }
        if (!active()) return null
        Controls.ensure(this)
        try {
            return when (request) {
                is Care.Read -> {
                    val result = VoiceJournal.read(target, request, active)
                    if (!active()) null else result.text
                }
                is Care.Write -> {
                    val current = selection ?: return null
                    val proposal = Proposal(current, request, connected = true)
                    val verified = VoiceJournal.verify(current, active)
                    if (!active()) return null
                    if (!verified.success) return verified.text
                    if (!proposal.valid(selection)) return "The log changed. Check Ask Bubsie before trying again."
                    if (request.action == "finishSleep" && !current.sleepActive) return "No sleep timer to finish."
                    if (pending?.valid(selection) == true) return "Another change awaits review in Ask Bubsie."
                    pending = proposal
                    dialog?.offer()
                    "Nothing saved. Open Ask Bubsie within a minute to review the change."
                }
                is Care.Missing -> null
            }
        } finally {
            Controls.releaseWhenIdle()
        }
    }

    fun takeProposal(): Proposal? {
        val proposal = pending
        pending = null
        return proposal?.takeIf { connectedTo(it.target) && it.valid(selection) }
    }
}

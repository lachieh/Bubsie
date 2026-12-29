package app.bubsie.mobile

import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.os.Handler
import android.os.Looper

// The OS stores only a wake request. Rune restores the active account and journal.
class ReplayJob : JobService() {
    companion object {
        private const val ID = -1 // TimerJob IDs are non-negative.
        private var running: ReplayJob? = null
        private var scheduled: Boolean? = null

        fun update(context: Context, pending: Boolean) {
            running?.let {
                if (!pending) it.finish(false)
                return
            }
            if (scheduled == pending) return
            val scheduler = context.getSystemService(JobScheduler::class.java)
            if (!pending) {
                scheduler.cancel(ID)
                scheduled = false
                return
            }
            val job = JobInfo.Builder(ID, ComponentName(context, ReplayJob::class.java))
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                .setMinimumLatency(30_000)
                .setPersisted(true)
                .setBackoffCriteria(30_000, JobInfo.BACKOFF_POLICY_EXPONENTIAL)
                .build()
            scheduled = scheduler.getPendingJob(ID) != null ||
                scheduler.schedule(job) == JobScheduler.RESULT_SUCCESS
        }
    }

    private lateinit var parameters: JobParameters
    private val main = Handler(Looper.getMainLooper())
    private val timeout = Runnable { finish(true) }

    override fun onStartJob(params: JobParameters): Boolean {
        parameters = params
        running = this
        main.postDelayed(timeout, 45_000)
        Controls.start(this, "replay") { finish(false) }
        return true
    }

    private fun release(retry: Boolean) {
        main.removeCallbacks(timeout)
        running = null
        scheduled = retry
        Controls.stop("replay")
    }

    private fun finish(retry: Boolean) {
        if (running !== this) return
        release(retry)
        jobFinished(parameters, retry)
    }

    override fun onStopJob(params: JobParameters): Boolean {
        release(true)
        return true
    }
}

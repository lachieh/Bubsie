package app.bubsie.mobile

import android.app.appfunctions.AppFunctionException
import android.app.appfunctions.ExecuteAppFunctionRequest
import android.app.appfunctions.ExecuteAppFunctionResponse
import android.app.appsearch.GenericDocument
import android.content.Context
import android.os.CancellationSignal
import android.os.OutcomeReceiver
import androidx.annotation.RequiresApi
import androidx.appfunctions.AppFunctionManager
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlin.coroutines.resume

@RequiresApi(36)
internal object ConnectedCare {
    private const val READ = CareFunctionService.FUNCTION_ID_READ_CARE
    private const val PREPARE = CareFunctionService.FUNCTION_ID_PREPARE_CARE

    suspend fun setEnabled(context: Context, enabled: Boolean) {
        val manager = checkNotNull(AppFunctionManager.getInstance(context))
        val state = if (enabled) AppFunctionManager.APP_FUNCTION_STATE_ENABLED
            else AppFunctionManager.APP_FUNCTION_STATE_DISABLED
        for (id in listOf(READ, PREPARE)) manager.setAppFunctionEnabled(id, state)
    }

    // Android 16's original index knows IDs but lacks parameter descriptions.
    // Invoke our own registered function by its generated ID through the platform.
    suspend fun invoke(context: Context, action: String): String = suspendCancellableCoroutine { result ->
        val manager = context.getSystemService(android.app.appfunctions.AppFunctionManager::class.java)
        val data = GenericDocument.Builder<GenericDocument.Builder<*>>("", "", "")
        val id = if (action == "lastFeed") {
            data.setPropertyString("question", action)
            READ
        } else {
            data.setPropertyString("action", action).setPropertyString("value", if (action == "diaper") "wet" else "")
            PREPARE
        }
        val request = ExecuteAppFunctionRequest.Builder(context.packageName, id)
            .setParameters(data.build()).build()
        val signal = CancellationSignal()
        result.invokeOnCancellation { signal.cancel() }
        manager.executeAppFunction(request, context.mainExecutor, signal,
            object : OutcomeReceiver<ExecuteAppFunctionResponse, AppFunctionException> {
                override fun onResult(response: ExecuteAppFunctionResponse) {
                    result.resume(response.resultDocument.getPropertyString(
                        ExecuteAppFunctionResponse.PROPERTY_RETURN_VALUE
                    ) ?: "Android returned no answer.")
                }
                override fun onError(error: AppFunctionException) {
                    android.util.Log.w("BubsieVoice", "AppFunction error ${error.errorCode}")
                    result.resume("Android couldn’t complete that request. Check access and try again.")
                }
            })
    }
}

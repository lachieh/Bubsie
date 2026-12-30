package app.bubsie.mobile

import androidx.annotation.RequiresApi
import androidx.appfunctions.AppFunctionDeclaration
import androidx.appfunctions.AppFunctionInvalidArgumentException
import androidx.appfunctions.AppFunctionPermissionRequiredException
import androidx.appfunctions.AppFunctionService
import androidx.appfunctions.AppFunctionServiceEntryPoint
import androidx.appfunctions.AppFunctionStringValueConstraint

@RequiresApi(36)
@AppFunctionServiceEntryPoint(
    serviceName = "CareFunctionService",
    appFunctionXmlFileName = "bubsie_care",
)
abstract class CareFunctions : AppFunctionService() {
    /**
     * Answer one question from recent care logs for the baby selected in Bubsie.
     * @param question Last feed, last nursing side, diapers today, running timers, overnight summary or activity since my last entry.
     * @return A short care summary. Do not infer anything else from the result.
     */
    @AppFunctionDeclaration(isDescribedByKDoc = true, isEnabled = false)
    suspend fun readCare(
        @AppFunctionStringValueConstraint(enumValues = ["lastFeed", "lastSide", "diapers", "elapsed", "overnight", "missed"])
        question: String,
    ): String {
        val request = Care.parse(question, "") as? Care.Read
            ?: throw AppFunctionInvalidArgumentException("Choose a supported question.")
        return connected(request)
    }

    /**
     * Prepare one change for the selected baby now. Nothing is recorded until the caregiver confirms in Ask Bubsie.
     * @param action Log a diaper, bottle or pumped milk, start or finish sleep, nursing or pumping, or switch nursing sides.
     * @param value For diaper use wet, soiled or both. For breast use left or right. For bottle or milk use the exact amount and unit such as 90 ml or 3 oz. For other actions pass an empty string.
     * @return Instructions to review the change. Never report it as saved.
     */
    @AppFunctionDeclaration(isDescribedByKDoc = true, isEnabled = false)
    suspend fun prepareCare(
        @AppFunctionStringValueConstraint(enumValues = ["diaper", "bottle", "milk", "sleep", "finishSleep", "breast", "switch", "finishFeed", "pump", "finishPump"])
        action: String,
        value: String,
    ): String {
        val request = Care.parse(action, value) as? Care.Write
            ?: throw AppFunctionInvalidArgumentException("Check the action and required details.")
        return connected(request)
    }

    private suspend fun connected(request: Care): String =
        (application as VoiceApplication).connected(request)
            ?: throw AppFunctionPermissionRequiredException("Unlock and allow connected apps in Ask Bubsie settings.")
}

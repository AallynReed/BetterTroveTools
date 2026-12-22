package net.aallyn.btt

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import net.aallyn.btt.calculators.CalculatorsModel
import org.json.JSONObject

/** State that outlives the activity. */
object App {
    sealed interface Phase {
        data object Loading : Phase
        data object Ready : Phase
        data class Failed(val cause: Throwable) : Phase
    }

    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var starting: Job? = null

    var phase by mutableStateOf<Phase>(Phase.Loading)
        private set
    var version = ""
        private set

    val calculators by lazy { CalculatorsModel(scope) }

    fun start(context: Context) {
        if (phase == Phase.Ready || starting?.isActive == true) return
        val app = context.applicationContext
        phase = Phase.Loading
        starting = scope.launch {
            phase = try {
                withContext(Dispatchers.IO) { Core.start(app) }
                Settings.load()
                Strings.load(Settings.locale)
                version = JSONObject(Core.raw("get_app_metadata")).getString("APP_VERSION")
                Phase.Ready
            } catch (e: Throwable) {
                android.util.Log.e("btt", "could not start", e)
                Phase.Failed(e)
            }
        }
    }

    fun setLanguage(code: String) {
        Settings.set("locale", code)
        scope.launch { Strings.load(code) }
    }
}

data class Notice(val text: String, val error: Boolean)

/** One short message over the page at a time, newest first. */
object Notices {
    var current by mutableStateOf<Notice?>(null)
        private set

    fun show(text: String, error: Boolean = false) {
        current = Notice(text, error)
    }

    fun dismiss(notice: Notice) {
        if (current === notice) current = null
    }
}

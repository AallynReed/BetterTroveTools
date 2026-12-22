package net.aallyn.btt

import android.content.Context
import android.content.res.AssetManager
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import net.aallyn.btt.about.AboutModel
import net.aallyn.btt.calculators.CalculatorsModel
import net.aallyn.btt.feedback.FeedbackModel
import net.aallyn.btt.gems.GemsModel
import net.aallyn.btt.home.HomeModel
import net.aallyn.btt.home.readSchedules
import net.aallyn.btt.reminders.Reminders
import net.aallyn.btt.settings.SettingsModel
import net.aallyn.btt.ui.Type
import net.aallyn.btt.update.Updates
import org.json.JSONArray
import org.json.JSONObject

/** State that outlives the activity. */
object App {
    sealed interface Phase {
        data object Loading : Phase
        data object Ready : Phase
        data class ImportFailed(val cause: ImportException) : Phase
        data class Failed(val cause: Throwable) : Phase
    }

    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var starting: Job? = null
    private lateinit var appContext: Context

    var phase by mutableStateOf<Phase>(Phase.Loading)
        private set
    var name = ""
        private set
    var version = ""
        private set
    var author = ""
        private set
    var description = ""
        private set

    lateinit var home: HomeModel
        private set
    val calculators by lazy { CalculatorsModel(scope) }
    val gems by lazy { GemsModel(scope) }
    val reminders by lazy { Reminders(appContext, scope) }
    val settings by lazy { SettingsModel() }
    val feedback by lazy { FeedbackModel(scope) }
    val updates by lazy { Updates(scope) }
    val about by lazy { AboutModel(scope) }

    fun start(context: Context) {
        if (phase == Phase.Ready || starting?.isActive == true) return
        val app = context.applicationContext
        appContext = app
        phase = Phase.Loading
        Type.productSans = FontFamily(Font("fonts/product_sans.ttf", app.assets))
        starting = scope.launch {
            phase = try {
                coroutineScope {
                    val shared = async { Strings.prepare(app.assets) }
                    withContext(Dispatchers.IO) { Core.start(app) }
                    val schedules = async { readSchedules() }
                    WebImport.run(app)
                    Settings.load()
                    shared.await()
                    Strings.load(app.assets, Settings.locale)
                    home = HomeModel(scope, schedules.await())
                }
                val about = JSONObject(Core.raw("get_app_metadata"))
                name = about.getString("APP_NAME")
                version = about.getString("APP_VERSION")
                author = about.getString("APP_AUTHOR")
                description = about.getString("APP_DESCRIPTION")
                updates.seed()
                reminders.sync()
                Phase.Ready
            } catch (e: ImportException) {
                android.util.Log.e("btt", "could not import the old data", e)
                Phase.ImportFailed(e)
            } catch (e: Throwable) {
                android.util.Log.e("btt", "could not start", e)
                Phase.Failed(e)
            }
        }
    }

    /** Starts without the old data. It stays in the web view's storage and in the saved copy. */
    fun startWithoutImport(context: Context) {
        val app = context.applicationContext
        scope.launch {
            WebImport.skip(app)
            start(app)
        }
    }

    /** Something core sent on its own. Kept in the order core sent it. */
    fun receive(name: String, args: JSONArray, keep: String) {
        scope.launch(Dispatchers.Main) {
            when (name) {
                "add_external_request" -> Requests.started(keep, args.getString(0), args.getString(1))
                "remove_external_request" -> Requests.finished(args.getJSONObject(0).getString("\$rid"), args.getBoolean(1))
                else -> if (!::home.isInitialized || !home.receive(name, args)) android.util.Log.w("btt", "nothing here takes $name yet")
            }
        }
    }

    fun setLanguage(assets: AssetManager, code: String) {
        Settings.set("locale", code)
        scope.launch {
            Strings.load(assets, code)
            reminders.sync()
        }
    }
}

data class Notice(val text: String, val error: Boolean, val action: Pair<String, () -> Unit>? = null)

/** One short message over the page at a time, newest first. */
object Notices {
    var current by mutableStateOf<Notice?>(null)
        private set

    fun show(text: String, error: Boolean = false, action: Pair<String, () -> Unit>? = null) {
        current = Notice(text, error, action)
    }

    fun dismiss(notice: Notice) {
        if (current === notice) current = null
    }
}

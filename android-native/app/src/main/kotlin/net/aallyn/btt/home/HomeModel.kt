package net.aallyn.btt.home

import android.content.res.AssetManager
import android.os.SystemClock
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.time.ZoneId
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import net.aallyn.btt.Core
import net.aallyn.btt.Notices
import net.aallyn.btt.Settings
import net.aallyn.btt.Strings
import net.aallyn.btt.gems.objects
import net.aallyn.btt.gems.strings
import net.aallyn.btt.gems.text
import net.aallyn.btt.reason
import net.aallyn.btt.ui.Glyph
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

private const val ORDER = "home_section_order_v1"
private const val FOLDED = "home_section_collapsed_v1"
private const val QUICK = "home_quick_tools_v1"
private const val SUPPORT = "home_support_card_dismissed_v1"
private const val VISITS = "home_nav_visits"
private const val CATEGORY = "home_news_category_v1"
private const val SHOP_OFFERS = "show_news_shop_offers"

private const val MINUTE_MS = 60_000L

/** The last good answer stays while a new one loads or when it fails. */
data class Feed<T>(val items: List<T> = emptyList(), val loading: Boolean = true, val failed: Boolean = false)

data class Media(val url: String, val thumb: String, val title: String, val channel: String, val published: Long?, val viewers: Long?, val verified: Boolean)

enum class Platform(val title: String, val glyph: Glyph) { Bilibili("BiliBili", Glyph.Bilibili), YouTube("YouTube", Glyph.YouTube), Twitch("Twitch", Glyph.Twitch) }

data class Event(val name: String, val category: String, val url: String, val image: String, val start: Long, val end: Long)

data class Activity(val hour: Double?, val day: Double?, val week: Double?, val measured: Long?, val method: String)

sealed interface Sheet {
    data class Buffs(val daily: Boolean) : Sheet
    data class Upcoming(val kind: Kind) : Sheet
    data object Calendar : Sheet
    data object Giveaways : Sheet
}

/** Every answer is read off the main thread, which is busy drawing while the app starts. One that fails keeps what `old` had. */
suspend fun readSchedules(old: Schedules = Schedules()): Schedules = withContext(Dispatchers.IO) {
    Schedules(
        part("get_current_server_data", old.server, ::server),
        part("get_d15_rotation", old.d15) { cycle(it, "rotations") },
        part("get_wild_mana_rotation", old.mana) { cycle(it, "future") },
        part("get_stampy_rotation", old.stampy) { cycle(it, "future") },
        part("get_gardening_rotation", old.gardening, ::gardening),
    )
}

private suspend fun <T> part(command: String, old: T?, read: (JSONObject) -> T): T? = try {
    read(Core.request(command))
} catch (e: CancellationException) {
    throw e
} catch (e: Exception) {
    Log.w("btt", "$command: ${e.message}")
    if (old == null) Notices.show(e.message ?: e.toString(), error = true)
    old
}

class HomeModel(private val scope: CoroutineScope, first: Schedules) {
    var now by mutableLongStateOf(clock())
        private set

    var youtube by mutableStateOf(Feed<Media>())
        private set
    var twitch by mutableStateOf(Feed<Media>())
        private set
    var bilibili by mutableStateOf(Feed<Media>())
        private set
    var events by mutableStateOf(Feed<Event>())
        private set
    var news by mutableStateOf(Feed<Article>())
        private set
    var openGiveaways by mutableStateOf(Feed<Giveaway>())
        private set
    var upcomingGiveaways by mutableStateOf(Feed<Giveaway>())
        private set
    var endedGiveaways by mutableStateOf(Feed<Giveaway>())
        private set
    var activity by mutableStateOf(Feed<Activity>())
        private set
    var chaos by mutableStateOf<Chaos?>(null)
        private set
    var schedules by mutableStateOf(first)
        private set
    var timeline by mutableStateOf<Timeline?>(null)
        private set
    var timelineFailed by mutableStateOf(false)
        private set

    var sheet by mutableStateOf<Sheet?>(null)
    private var pickedPlatform by mutableStateOf(Platform.YouTube)
    var troveTime by mutableStateOf(false)
        private set
    val zone: ZoneId get() = if (troveTime) TroveZone else ZoneId.systemDefault()

    var order by mutableStateOf(sectionOrder((Settings.pref(ORDER) as? JSONArray).strings()))
        private set
    var folded by mutableStateOf((Settings.pref(FOLDED) as? JSONObject).let { o -> Section.entries.filter { o?.opt(it.key) == true }.toSet() })
        private set
    var category by mutableStateOf((Settings.pref(CATEGORY) as? String)?.takeIf { it != "all" })
        private set
    var supportHidden by mutableStateOf(Settings.pref(SUPPORT) == true)
        private set

    var customTools by mutableStateOf(false)
        private set

    /** Keeps the ids of tools Android does not have until their slot is changed. Null until someone customizes. */
    private var picked by mutableStateOf<List<String?>?>(null)
    var editingTools by mutableStateOf(false)
        private set
    var slot by mutableStateOf<Int?>(null)
        private set
    private var visits by mutableStateOf(emptyMap<String, Double>())

    private var live = false
    private var watching = false
    private var activityOff by mutableStateOf(false)
    private var refreshedAt: Long? = null
    private var communityAt = 0L
    private var newsAt = 0L
    private var reset = nextReset(now)
    private var asked: List<Any>? = null
    private val seen = HashMap<String, String>()
    private val missed = LinkedHashSet<String>()

    init {
        (Settings.pref(QUICK) as? JSONObject)?.let { saved ->
            customTools = saved.text("mode") == "custom"
            picked = saved.optJSONArray("custom")?.let { a -> List(a.length()) { a.opt(it) as? String } }
        }
        readVisits()
    }

    val showCommunity get() = Settings.flag("show_community_content", true)
    val showNews get() = Settings.flag("show_official_news", true)
    val showActivity get() = Settings.flag("show_player_activity", true) && !activityOff && activity.items.isNotEmpty()
    val shopOffers get() = Settings.flag(SHOP_OFFERS, false)
    private val chinese get() = Strings.language == "zh_CN"

    val platforms get() = if (chinese) Platform.entries else Platform.entries - Platform.Bilibili
    val platform get() = pickedPlatform.takeIf { it in platforms } ?: Platform.YouTube
    val media
        get() = when (platform) {
            Platform.YouTube -> youtube
            Platform.Twitch -> twitch
            Platform.Bilibili -> bilibili
        }

    fun shown(section: Section) = when (section) {
        Section.Streams -> showCommunity
        Section.News -> showNews
        Section.Rotations -> true
    }

    val tools: List<Tool?>
        get() {
            val ids = if (customTools) picked ?: mostVisited(visits) else mostVisited(visits)
            return List(SLOTS) { i -> ids.getOrNull(i)?.let { id -> Tools.find { it.id == id } } }
        }

    /** Keeps Home current for as long as it is on screen. */
    suspend fun watch() {
        watching = true
        try {
            now = clock()
            readVisits()
            val asks = listOf(chinese, showCommunity, showNews, Settings.flag("show_player_activity", true))
            if (chinese && asked?.first() != true) pickedPlatform = Platform.Bilibili
            val force = asks != asked || now >= reset
            asked = asks
            reset = nextReset(now)
            loadSchedules()
            refresh(news = true, force)
            missed.toList().also { missed.clear() }.forEach(::refreshPart)
            while (true) {
                delay(MINUTE_MS - System.currentTimeMillis() % MINUTE_MS)
                tick()
            }
        } finally {
            watching = false
        }
    }

    private fun tick() {
        now = clock()
        loadSchedules()
        if (now >= reset) {
            reset = nextReset(now)
            refresh(news = false, force = true)
            if (sheet == Sheet.Calendar) loadTimeline()
        } else if ((!live || broken()) && since(refreshedAt) >= 2 * MINUTE_MS) {
            refresh(news.failed, force = true)
        } else if (since(communityAt) >= 10 * MINUTE_MS) {
            loadCommunity()
        }
        if (since(newsAt) >= 30 * MINUTE_MS) loadNews()
    }

    private fun refresh(news: Boolean, force: Boolean) {
        val fresh = if (live && !broken()) 5 * MINUTE_MS else MINUTE_MS / 2
        if (!force && since(refreshedAt) < fresh) return
        refreshedAt = SystemClock.elapsedRealtime()
        loadCommunity()
        if (news) loadNews()
        loadGiveaways()
        loadActivity()
        loadChaos()
    }

    private fun broken() = listOf(youtube, events, news, openGiveaways, upcomingGiveaways, endedGiveaways).any { it.failed }

    private fun loadCommunity() {
        if (!showCommunity) return
        communityAt = SystemClock.elapsedRealtime()
        ask("get_youtube_videos")
        ask("get_twitch_streams")
        if (chinese) ask("get_bilibili_videos")
        ask("get_trovesaurus_events")
    }

    private fun loadNews() {
        if (!showNews) return
        newsAt = SystemClock.elapsedRealtime()
        news = news.copy(loading = true)
        ask("get_trove_news")
    }

    private fun loadGiveaways() {
        openGiveaways = openGiveaways.copy(loading = true)
        upcomingGiveaways = upcomingGiveaways.copy(loading = true)
        endedGiveaways = endedGiveaways.copy(loading = true)
        ask("get_giveaways")
        ask("get_upcoming_giveaways")
        ask("get_ended_giveaways")
    }

    private fun loadActivity() {
        if (activityOff || !Settings.flag("show_player_activity", true)) return
        activity = activity.copy(loading = true)
        ask("get_player_activity")
    }

    /** Core answers these later, through `receive`. */
    private fun ask(command: String) = quietly(command) { Core.raw(command) }

    private fun loadChaos() = quietly("chaos chest") {
        val next = chaos(Core.reply("get_chaos_chest_data"))
        chaos = if (next.item == null) next.copy(item = chaos?.known(now)) else next
    }

    private fun loadSchedules() {
        scope.launch { schedules = readSchedules(schedules) }
    }

    fun loadTimeline() {
        timelineFailed = false
        val zone = zone
        scope.launch {
            try {
                val reply = Core.request("get_yearly_calendar_data")
                val made = withContext(Dispatchers.Default) { timeline(reply.getJSONArray("events"), clock(), zone) }
                if (zone == this@HomeModel.zone) timeline = made
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Log.w("btt", "calendar: ${e.message}")
                timelineFailed = true
            }
        }
    }

    fun useTroveTime(on: Boolean) {
        if (on == troveTime) return
        troveTime = on
        timeline = null
        loadTimeline()
    }

    private fun quietly(what: String, block: suspend () -> Unit) {
        scope.launch {
            try {
                block()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Log.w("btt", "$what: ${e.reason}")
            }
        }
    }

    /** Takes what core sends for Home. False when it is for something else. */
    fun receive(name: String, args: JSONArray): Boolean {
        if (name == "receive_live_event") {
            onLive(args.getString(0), args.getJSONObject(1))
            return true
        }
        val reply = args.opt(0) as? JSONObject ?: return false
        when (name) {
            "receive_youtube_videos" -> youtube = youtube.land(name, reply) { a -> videos(a) { it.text("channel") == "Trove" } }
            "receive_bilibili_videos" -> bilibili = bilibili.land(name, reply) { a ->
                videos(a) { false }.map { it.copy(thumb = "https://api.aallyn.net/v1/feeds/bilibili/image?url=${java.net.URLEncoder.encode(it.thumb, "UTF-8")}") }
            }
            "receive_twitch_streams" -> twitch = twitch.land(name, reply, ::streams)
            "receive_events_data" -> events = events.land(name, reply) { it.objects().map(::event) }
            "receive_trove_news" -> news = news.land(name, reply) { it.objects().map(::article) }
            "receive_giveaways" -> openGiveaways = openGiveaways.land(name, reply) { a -> a.objects().map(::giveaway).filter { it.open } }
            "receive_upcoming_giveaways" -> upcomingGiveaways = upcomingGiveaways.land(name, reply) { it.objects().map(::giveaway) }
            "receive_ended_giveaways" -> endedGiveaways = endedGiveaways.land(name, reply) { it.objects().map(::giveaway) }
            "receive_player_activity" -> {
                val data = reply.optJSONObject("data")
                activity = if (reply.optBoolean("success") && data != null) Feed(listOf(readActivity(data)), loading = false) else activity.copy(loading = false, failed = true)
                activityOff = Regex("\\b404\\b").containsMatchIn(reply.text("error"))
            }
            else -> return false
        }
        return true
    }

    private fun <T> Feed<T>.land(name: String, reply: JSONObject, read: (JSONArray) -> List<T>): Feed<T> = try {
        if (!reply.optBoolean("success")) throw JSONException(reply.text("error"))
        Feed(read(reply.getJSONArray("data")), loading = false)
    } catch (e: JSONException) {
        Log.w("btt", "$name: ${e.message}")
        copy(loading = false, failed = true)
    }

    /** Core opens the stream with everything's current state, so only what differs from last time is fetched. */
    private fun onLive(type: String, data: JSONObject) {
        if (type == "_status") {
            live = data.optBoolean("connected")
            if (live && watching && broken()) refresh(news = true, force = since(refreshedAt) >= 5_000)
            return
        }
        val slice = when (type) {
            "chaos" -> "${data.opt("ends_at")} ${data.opt("item")}"
            "activity", "trove_news", "giveaways" -> data.toString()
            else -> return
        }
        val before = seen.put(type, slice)
        if (before == null || before == slice) return
        if (watching) refreshPart(type) else missed += type
    }

    private fun refreshPart(type: String) = when (type) {
        "chaos" -> loadChaos()
        "activity" -> loadActivity()
        "trove_news" -> loadNews()
        else -> loadGiveaways()
    }

    fun pick(platform: Platform) {
        pickedPlatform = platform
    }

    fun fold(section: Section) {
        folded = if (section in folded) folded - section else folded + section
        Settings.setPref(FOLDED, JSONObject().also { o -> Section.entries.forEach { o.put(it.key, it in folded) } })
    }

    fun move(section: Section, by: Int) {
        order = moved(order, section, by, ::shown)
        Settings.setPref(ORDER, JSONArray(order.map { it.key }))
    }

    fun chooseCategory(next: String?) {
        category = next
        Settings.setPref(CATEGORY, next ?: "all")
    }

    fun toggleShopOffers() = Settings.set(SHOP_OFFERS, !shopOffers)

    fun hideSupport() {
        supportHidden = true
        Settings.setPref(SUPPORT, true)
    }

    fun editTools() {
        customTools = true
        if (picked.isNullOrEmpty()) picked = mostVisited(visits)
        editingTools = true
        slot = null
        saveTools()
    }

    fun doneTools() {
        editingTools = false
        slot = null
    }

    fun autoTools() {
        customTools = false
        doneTools()
        saveTools()
    }

    fun openSlot(i: Int?) {
        slot = i.takeIf { it != slot }
    }

    fun setTool(i: Int, id: String?) {
        val now = picked.orEmpty()
        picked = List(maxOf(SLOTS, now.size)) { if (it == i) id else now.getOrNull(it) }
        slot = null
        saveTools()
    }

    private fun saveTools() {
        val saved = JSONObject().put("mode", if (customTools) "custom" else "auto")
        picked?.let { all -> saved.put("custom", JSONArray().also { a -> all.forEach { a.put(it ?: JSONObject.NULL) } }) }
        Settings.setPref(QUICK, saved)
    }

    private fun readVisits() {
        val saved = Settings.pref(VISITS) as? JSONObject
        visits = saved?.keys()?.asSequence()?.associateWith { saved.optDouble(it, 0.0) }.orEmpty()
    }

    companion object {
        fun clock() = System.currentTimeMillis() / 1000

        private fun since(at: Long?) = if (at == null) Long.MAX_VALUE else SystemClock.elapsedRealtime() - at

        fun countVisit(screen: String) {
            val visits = JSONObject((Settings.pref(VISITS) as? JSONObject)?.toString() ?: "{}")
            Settings.setPref(VISITS, visits.put(screen, visits.optInt(screen) + 1))
        }

        private fun videos(all: JSONArray, verified: (JSONObject) -> Boolean) = all.objects()
            .map { Media(it.getString("url"), it.text("thumbnail_url"), it.text("title"), it.text("channel"), parseTime(it.text("published_at")), null, verified(it)) }
            .sortedByDescending { it.published ?: 0 }

        private fun streams(all: JSONArray) = all.objects().map {
            val login = it.getString("user_login")
            val thumb = it.text("thumbnail_url").replace("{width}", "440").replace("{height}", "248")
            Media("https://twitch.tv/$login", thumb, it.text("title"), it.text("user_name"), null, it.optLong("viewer_count"), login.equals("trovegame", ignoreCase = true))
        }.sortedByDescending { it.viewers }

        private fun event(o: JSONObject) = Event(
            o.text("name"), o.text("category"), o.text("url"), o.text("image").ifEmpty { o.text("icon") }.ifEmpty { "https://trovesaurus.com/images/logos/Sage_64.png" },
            o.optLong("startdate"), o.optLong("enddate"),
        )

        private fun readActivity(o: JSONObject): Activity {
            fun number(key: String) = (o.opt(key) as? Number)?.toDouble()
            return Activity(number("estimate"), number("estimate_24h"), number("estimate_7d"), (number("window_end")?.takeIf { it != 0.0 } ?: number("computed_at"))?.toLong(), o.text("methodology"))
        }
    }
}

/** `<daily or weekly>_buffs.json`, in the order of its numbers. */
suspend fun readBuffs(assets: AssetManager, daily: Boolean): List<Buff> = withContext(Dispatchers.IO) {
    val file = JSONObject(assets.open("core/web/assets/data/${if (daily) "daily" else "weekly"}_buffs.json").use { it.readBytes().decodeToString() })
    file.keys().asSequence().sortedBy { it.toInt() }.map { buff(file.getJSONObject(it)) }.toList()
}

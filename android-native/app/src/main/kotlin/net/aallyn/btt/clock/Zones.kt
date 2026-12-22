package net.aallyn.btt.clock

import java.time.Instant
import java.time.LocalDateTime
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.abs
import kotlin.math.roundToLong

/** `name` is a content token. A null zone is the device's own, read when it is needed. */
class Zone(val name: String, private val fixed: ZoneId?) {
    val id: ZoneId get() = fixed ?: ZoneId.systemDefault()
}

val TroveServer = Zone("Trove Server (Reset)", ZoneOffset.ofHours(-11))
val LocalZone = Zone("Local Time", null)

/** The web app's list and order. */
val zones = listOf(
    TroveServer,
    LocalZone,
    Zone("UTC", ZoneOffset.UTC),
    Zone("Brazil (Brasília)", ZoneId.of("America/Sao_Paulo")),
    Zone("US Eastern", ZoneId.of("America/New_York")),
    Zone("US Pacific", ZoneId.of("America/Los_Angeles")),
    Zone("Portugal / UK", ZoneId.of("Europe/Lisbon")),
    Zone("Central Europe (FR, DE, ES)", ZoneId.of("Europe/Paris")),
    Zone("Russia (Moscow)", ZoneId.of("Europe/Moscow")),
    Zone("China (Beijing)", ZoneId.of("Asia/Shanghai")),
    Zone("Japan & South Korea", ZoneId.of("Asia/Tokyo")),
    Zone("Australia (Sydney)", ZoneId.of("Australia/Sydney")),
)

/** Discord's timestamp styles. A null skeleton is the relative one. */
enum class Stamp(val code: Char, val title: String, val skeleton: String?) {
    ShortTime('t', "app.short_time", "jjmm"),
    LongTime('T', "app.long_time", "jjmmss"),
    ShortDate('d', "app.short_date", "yMMdd"),
    LongDate('D', "app.long_date", "yMMMMd"),
    ShortBoth('f', "app.short_d_t", "yMMMdjjmm"),
    LongBoth('F', "app.long_d_t", "yMMMMEEEEdjjmm"),
    Relative('R', "app.relative", null),
}

fun instant(wall: LocalDateTime, zone: ZoneId): Long = wall.atZone(zone).toEpochSecond()

private val utc = DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm:ss 'UTC'", Locale.ROOT).withZone(ZoneOffset.UTC)

fun utcText(ts: Long): String = utc.format(Instant.ofEpochSecond(ts))

fun discordText(ts: Long, stamp: Stamp) = "<t:$ts:${stamp.code}>"

enum class Span { Minutes, Hours, Days, Months }

/** How far `ts` is from `now`, negative when it has passed. */
fun distance(ts: Long, now: Long): Pair<Long, Span> {
    val minutes = (ts - now) / 60.0
    return when {
        abs(minutes) < 60 -> minutes.roundToLong() to Span.Minutes
        abs(minutes) < 1440 -> (minutes / 60).roundToLong() to Span.Hours
        abs(minutes) < 43_200 -> (minutes / 1440).roundToLong() to Span.Days
        else -> (minutes / 43_200).roundToLong() to Span.Months
    }
}

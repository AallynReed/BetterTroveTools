package net.aallyn.btt.home

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import net.aallyn.btt.openUrl
import net.aallyn.btt.t
import net.aallyn.btt.ui.Badge
import net.aallyn.btt.ui.Flow
import net.aallyn.btt.ui.Glyph
import net.aallyn.btt.ui.GlyphIcon
import net.aallyn.btt.ui.IconButton
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.LocalAccent
import net.aallyn.btt.ui.Micro
import net.aallyn.btt.ui.Picture
import net.aallyn.btt.ui.RemotePicture
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Surface
import net.aallyn.btt.ui.Type

private fun Section.look() = when (this) {
    Section.Streams -> Glyph.Image to "home.community_content"
    Section.News -> Glyph.Book to "home.official_news"
    Section.Rotations -> Glyph.RotateLeft to "home.today_in_trove"
}

@Composable
internal fun SectionCard(model: HomeModel, section: Section, index: Int, count: Int, wide: Boolean) = Surface {
    val folded = section in model.folded
    val (glyph, title) = section.look()
    val header = remember { BringIntoViewRequester() }
    var moved by remember { mutableStateOf(false) }
    val move = { by: Int ->
        moved = true
        model.move(section, by)
    }
    LaunchedEffect(index) {
        if (moved) {
            withFrameNanos {}
            header.bringIntoView()
        }
        moved = false
    }
    Row(Modifier.bringIntoViewRequester(header), verticalAlignment = Alignment.CenterVertically) {
        Row(
            Modifier.weight(1f).clip(controlShape).clickable(onClickLabel = t(if (folded) "native.home.expand" else "file_manager.collapse"), role = Role.Button) { model.fold(section) }.heightIn(min = 48.dp),
            Arrangement.spacedBy(Space.S2),
            Alignment.CenterVertically,
        ) {
            GlyphIcon(if (folded) Glyph.ChevronRight else Glyph.ChevronDown, 16.dp, Ink.Muted)
            GlyphIcon(glyph, 18.dp, LocalAccent.current)
            Text(t(title), Modifier.weight(1f).semantics { heading() }, style = Type.Heading)
        }
        if (count > 1) {
            IconButton(Glyph.ArrowUp, t("manage.move_up"), enabled = index > 0) { move(-1) }
            IconButton(Glyph.ArrowDown, t("manage.move_down"), enabled = index + 1 < count) { move(1) }
        }
    }
    if (!folded) {
        when (section) {
            Section.Streams -> Streams(model)
            Section.News -> News(model)
            Section.Rotations -> Rotations(model, wide)
        }
    }
}

@Composable
private fun Streams(model: HomeModel) {
    val context = LocalContext.current
    Pills { model.platforms.forEach { p -> Pill(p.title, p == model.platform, { model.pick(p) }, glyph = p.glyph) } }
    Text(t("home.results_are_pulled_from_platform_search_516ec8", "platform" to model.platform.title), color = Ink.Muted, style = Type.Label)
    val feed = model.media
    if (feed.items.isNotEmpty()) {
        LazyRow(horizontalArrangement = Arrangement.spacedBy(Space.S3)) { items(feed.items) { StreamCard(it, model.now) { context.openUrl(it.url) } } }
    } else if (feed.loading) {
        Note(Glyph.Clock, t("home.fetching_content"))
    } else {
        Note(Glyph.Image, t("home.no_content_available_right_now_check_bac_a102d0"))
    }
}

private val overPicture = Ink.Page.copy(alpha = 0.88f)

@Composable
private fun OnPicture(text: String, color: Color, modifier: Modifier) =
    Text(text, modifier.padding(Space.S2).clip(controlShape).background(overPicture).padding(horizontal = Space.S2, vertical = 3.dp), color = color, style = Type.Label, fontWeight = FontWeight.SemiBold)

@Composable
private fun PictureCard(width: Int, picture: @Composable (Modifier) -> Unit, onClick: () -> Unit, corner: @Composable (Modifier) -> Unit, content: @Composable () -> Unit) = Column(
    Modifier.width(width.dp).clip(controlShape).background(Ink.Raised).border(1.dp, Ink.Hairline, controlShape).clickable(role = Role.Button, onClick = onClick),
) {
    Box(Modifier.fillMaxWidth().aspectRatio(16f / 9f).background(Ink.Page), Alignment.Center) {
        picture(Modifier.matchParentSize())
        corner(Modifier.align(Alignment.TopEnd))
    }
    Column(Modifier.padding(horizontal = Space.S3, vertical = Space.S2), Arrangement.spacedBy(Space.S1)) { content() }
}

@Composable
private fun StreamCard(media: Media, now: Long, onClick: () -> Unit) = PictureCard(
    240,
    { RemotePicture(media.thumb, it, ContentScale.Crop) { Picture("no_preview.png", 72.dp) } },
    onClick,
    { corner ->
        if (media.viewers != null) OnPicture(t("native.home.live_viewers", "count" to Dates.number(media.viewers)), Ink.DangerText, corner)
        else if (media.published != null) OnPicture(Dates.ago(media.published, now), Ink.Text, corner)
    },
) {
    Text(media.title, fontWeight = FontWeight.SemiBold, minLines = 2, maxLines = 2, overflow = TextOverflow.Ellipsis)
    Row(horizontalArrangement = Arrangement.spacedBy(Space.S1), verticalAlignment = Alignment.CenterVertically) {
        Text(media.channel, Modifier.weight(1f, fill = false), color = Ink.Muted, style = Type.Label, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (media.verified) GlyphIcon(Glyph.CircleCheck, 13.dp, Ink.Success, t("home.verified"))
    }
}

@Composable
private fun News(model: HomeModel) {
    val context = LocalContext.current
    val news = model.news
    val shop = model.shopOffers
    Pill(t(if (shop) "home.hide_shop_offers" else "home.show_shop_offers"), shop, model::toggleShopOffers)
    val categories = newsCategories(news.items, shop)
    if (categories.isNotEmpty()) Pills {
        Pill(t("home.all"), model.category == null, { model.chooseCategory(null) })
        categories.forEach { (name, count) -> Pill(t(name), model.category == name, { model.chooseCategory(name) }, count) }
    }
    val shown = shownNews(news.items, shop, model.category)
    when {
        shown.isNotEmpty() -> LazyRow(horizontalArrangement = Arrangement.spacedBy(Space.S3)) { items(shown) { NewsCard(it, model.now) { if (it.url.isNotEmpty()) context.openUrl(it.url) } } }
        news.items.isNotEmpty() -> Note(Glyph.Book, t(if (model.category == null) "home.no_news_articles_are_available_right_now" else "home.no_news_articles_match_this_filter"))
        news.loading -> Note(Glyph.Clock, t("home.loading_trove_news"))
        news.failed -> Note(Glyph.Warning, t("home.failed_to_fetch_trove_news"), bad = true)
        else -> Note(Glyph.Book, t("home.no_news_articles_are_available_right_now"))
    }
}

@Composable
private fun NewsCard(article: Article, now: Long, onClick: () -> Unit) = PictureCard(
    280,
    { box ->
        RemotePicture(article.image, box, ContentScale.Crop) { Picture("no_preview.png", 72.dp) }
    },
    onClick,
    { corner -> if (article.category.isNotEmpty()) OnPicture(t(article.category), LocalAccent.current, corner) },
) {
    Text(listOf(article.published?.let { Dates.ago(it, now) }.orEmpty(), article.author).filter { it.isNotEmpty() }.joinToString("  |  "), color = Ink.Muted, style = Type.Label, maxLines = 1, overflow = TextOverflow.Ellipsis)
    Text(article.title, fontWeight = FontWeight.SemiBold, minLines = 2, maxLines = 2, overflow = TextOverflow.Ellipsis)
    Text(article.summary, color = Ink.Muted, style = Type.Label, minLines = 3, maxLines = 3, overflow = TextOverflow.Ellipsis)
    Row(horizontalArrangement = Arrangement.spacedBy(Space.S1), verticalAlignment = Alignment.CenterVertically) {
        Text(t("home.read_article"), color = LocalAccent.current, style = Type.Label, fontWeight = FontWeight.SemiBold)
        GlyphIcon(Glyph.External, 13.dp, LocalAccent.current)
    }
}

@Composable
private fun Rotations(model: HomeModel, wide: Boolean) {
    Row(horizontalArrangement = Arrangement.spacedBy(Space.S1), verticalAlignment = Alignment.CenterVertically) {
        GlyphIcon(Glyph.Clock, 14.dp, Ink.Muted)
        Text(t("home.trove_time"), color = Ink.Muted, style = Type.Label)
        Text(Dates.format(model.now, Dates.CLOCK, TroveZone), style = Type.Label, fontWeight = FontWeight.Bold)
    }
    val left: @Composable (Modifier) -> Unit = { modifier ->
        Column(modifier, Arrangement.spacedBy(Space.S3)) {
            Buffs(model)
            Events(model)
        }
    }
    val right: @Composable (Modifier) -> Unit = { modifier -> Column(modifier, Arrangement.spacedBy(Space.S3)) { Merchants(model) } }
    if (wide) Row(horizontalArrangement = Arrangement.spacedBy(Space.S4)) {
        left(Modifier.weight(1f))
        right(Modifier.weight(1f))
    } else {
        left(Modifier)
        right(Modifier)
    }
}

@Composable
private fun Subhead(glyph: Glyph, title: String) = Row(Modifier.padding(top = Space.S1), Arrangement.spacedBy(Space.S2), Alignment.CenterVertically) {
    GlyphIcon(glyph, 16.dp, LocalAccent.current)
    Text(t(title), Modifier.semantics { heading() }, fontWeight = FontWeight.SemiBold)
}

@Composable
private fun Buffs(model: HomeModel) {
    val context = LocalContext.current
    Subhead(Glyph.Star, "home.active_buffs")
    val server = model.schedules.server
    if (server == null) Note(Glyph.Clock, t("home.fetching_server_data"))
    server?.let {
        BuffCard(it.daily, "home.daily_name") {
            BuffList(it.daily.basic, "native.home.basic", Ink.Muted, Modifier.weight(1f))
            BuffList(it.daily.patron, "common.patron", Ink.Warning, Modifier.weight(1f))
        }
        BuffCard(it.weekly, "home.weekly_name") { BuffList(it.weekly.basic, null, Ink.Muted, Modifier.weight(1f)) }
    }
    model.chaos?.let { chaos ->
        val item = chaos.known(model.now)
        val page = item?.page.orEmpty()
        Slab(edge = ChaosColor.copy(alpha = 0.5f), onClick = if (page.isEmpty()) null else ({ context.openUrl("https://trovesaurus.com/$page") })) {
            ChaosPicture(item, Modifier.size(40.dp))
            Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
                Micro(t("home.chaos_chest"))
                Text(if (item == null) t("home.we_dont_know_the_item_yet") else t(item.name), fontWeight = FontWeight.SemiBold)
                TimedText(chaosTime(chaos, model.now))
            }
            if (page.isNotEmpty()) GlyphIcon(Glyph.External, 14.dp, Ink.Muted)
        }
    }
}

@Composable
private fun BuffCard(buff: Buff, title: String, content: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit) {
    val edge = hue(buff.color).copy(alpha = 0.6f)
    Column(Modifier.fillMaxWidth().clip(controlShape).background(Ink.Page).border(1.dp, edge, controlShape)) {
        Box {
            if (buff.banner.isNotEmpty()) {
                RemotePicture(buff.banner, Modifier.matchParentSize(), ContentScale.Crop)
                Box(Modifier.matchParentSize().background(Brush.horizontalGradient(0.2f to Color.Black.copy(alpha = 0.9f), 1f to Color.Black.copy(alpha = 0.1f))))
            }
            Row(Modifier.heightIn(min = 44.dp).padding(horizontal = Space.S3, vertical = Space.S2), Arrangement.spacedBy(Space.S2), Alignment.CenterVertically) {
                BuffMark(buff)
                Text(t(title, "name" to t(buff.name)), Modifier.weight(1f), fontWeight = FontWeight.SemiBold)
            }
        }
        Row(Modifier.padding(Space.S3), Arrangement.spacedBy(Space.S3), content = content)
    }
}

@Composable
private fun BuffList(buffs: List<String>, title: String?, color: Color, modifier: Modifier) = Column(modifier, Arrangement.spacedBy(3.dp)) {
    if (title != null) Row(horizontalArrangement = Arrangement.spacedBy(Space.S1), verticalAlignment = Alignment.CenterVertically) {
        GlyphIcon(Glyph.Crown, 12.dp, color)
        Micro(t(title), color)
    }
    buffs.forEach { Text(t(it), style = Type.Label) }
}

@Composable
private fun Events(model: HomeModel) {
    val context = LocalContext.current
    if (!model.showCommunity) return
    Subhead(Glyph.Calendar, "home.community_events")
    val events = model.events
    when {
        events.items.isNotEmpty() -> events.items.forEach { event -> EventCard(event, model) { context.openUrl(event.url) } }
        events.loading -> Note(Glyph.Clock, t("home.loading_trovesaurus_calendar"))
        events.failed -> Note(Glyph.Warning, t("home.failed_to_fetch_events_from_trovesaurus"), bad = true)
        else -> Note(Glyph.Calendar, t("home.no_community_events_scheduled_right_now"))
    }
}

@Composable
private fun EventCard(event: Event, model: HomeModel, onClick: () -> Unit) = Slab(onClick = if (event.url.isEmpty()) null else onClick) {
    val now = model.now
    RemotePicture(event.image, Modifier.size(44.dp)) { GlyphIcon(Glyph.Calendar, 20.dp, Ink.Muted) }
    Column(Modifier.weight(1f), Arrangement.spacedBy(Space.S1)) {
        Text(t(event.name), fontWeight = FontWeight.SemiBold)
        Text(listOf(t(event.category), Dates.range(event.start, event.end, Dates.DATE, model.zone)).filter { it.isNotEmpty() }.joinToString("  |  "), color = Ink.Muted, style = Type.Label)
        when {
            now < event.start -> Badge(inTime("home.starts_in_time", event.start, now), LocalAccent.current)
            now < event.end -> Badge(inTime("home.ends_in_time", event.end, now), Ink.Success)
            else -> Badge(t("home.ended"), Ink.Muted)
        }
    }
    if (event.url.isNotEmpty()) GlyphIcon(Glyph.External, 14.dp, Ink.Muted)
}

@Composable
private fun Merchants(model: HomeModel) {
    Subhead(Glyph.Cubes, "home.merchants_schedules")
    Slab(fill = Ink.Raised, onClick = { model.sheet = Sheet.Calendar }) {
        GlyphIcon(Glyph.Calendar, 22.dp, Ink.Text)
        Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
            Text(t("home.yearly_rotation_calendar"), fontWeight = FontWeight.SemiBold)
            Text(t("home.see_the_full_merchant_and_buff_timeline_001166"), color = Ink.Muted, style = Type.Label)
        }
        GlyphIcon(Glyph.ChevronRight, 16.dp, Ink.Muted)
    }
    val schedules = model.schedules
    cards(schedules, model.now).forEach { card -> MerchantCard(card, if (card.kind == Kind.D15) ({ model.sheet = Sheet.Upcoming(Kind.D15) }) else null) }
}

@Composable
private fun MerchantCard(card: Card, onClick: (() -> Unit)?) {
    val color = Color(card.color)
    Slab(edge = if (card.urgent) Ink.Danger else color.copy(alpha = if (card.active) 0.55f else 0.25f), onClick = onClick) {
        Tile(color) { GlyphIcon(card.kind.glyph(), 18.dp, color) }
        Column(Modifier.weight(1f), Arrangement.spacedBy(Space.S1)) {
            Flow {
                Text(card.name, color = if (card.active) Ink.Text else Ink.Muted, fontWeight = FontWeight.SemiBold)
                Badge(t(card.status), if (card.active) Ink.Success else Ink.Muted)
                if (card.urgent) Badge(t("home.leaves_soon"), Ink.DangerText)
            }
            TimedText(card.time)
            if (card.biomes.isNotEmpty()) Flow { card.biomes.forEach { BiomePill(it) } }
        }
        if (onClick != null) GlyphIcon(Glyph.ChevronRight, 16.dp, Ink.Muted)
    }
}

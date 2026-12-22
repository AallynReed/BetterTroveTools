package net.aallyn.btt.about

import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.Hyphens
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import net.aallyn.btt.App
import net.aallyn.btt.copyText
import net.aallyn.btt.openUrl
import net.aallyn.btt.t
import net.aallyn.btt.ui.Badge
import net.aallyn.btt.ui.BttButton
import net.aallyn.btt.ui.BttDialog
import net.aallyn.btt.ui.Glyph
import net.aallyn.btt.ui.GlyphIcon
import net.aallyn.btt.ui.IconButton
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.LocalAccent
import net.aallyn.btt.ui.Micro
import net.aallyn.btt.ui.Radius
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Surface
import net.aallyn.btt.ui.Type

private const val REPO = "https://github.com/AallynReed/BetterTroveTools"
private const val DISCORD = "https://discord.gg/Y7P2k99zAz"
private const val PACKAGER = "https://github.com/Redhawk18"
private val donateLinks = listOf("about.donate_cta_paypal" to "paypal.me/waterin", "about.donate_cta_kofi" to "ko-fi.com/aallyn", "about.donate_cta_bmac" to "buymeacoffee.com/aallyn")

private const val PROOFREADER = "about.translation_proofreading_technical_frame_738d06"
private val translators = listOf(
    "about.liulianf" to PROOFREADER,
    "about.mewscat" to PROOFREADER,
    "about.d_fairytail" to PROOFREADER,
    "about.star_ss" to PROOFREADER,
    "about.leafgreen_snake" to "about.translation_contributor",
)

/** A line break inside a paragraph. The file is wrapped for 80 columns. */
private val hardWrap = Regex("(?<!\\n)\\n(?!\\n)")

private enum class Sheet { Changelog, License, OpenSource }

@Composable
fun AboutScreen(model: AboutModel, onShown: () -> Unit) {
    var sheet by rememberSaveable { mutableStateOf<Sheet?>(null) }
    LaunchedEffect(Unit) {
        model.open()
        onShown()
    }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val wide = maxWidth >= 720.dp
        val gap = Arrangement.spacedBy(Space.S3)
        Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), Alignment.TopCenter) {
            Column(Modifier.widthIn(max = 980.dp).fillMaxWidth().padding(if (wide) Space.Surface else Space.S2).padding(bottom = Space.S4), gap) {
                Header(model)
                Donate(wide)
                if (wide) {
                    Row(horizontalArrangement = gap) {
                        Column(Modifier.weight(1f), gap) { Community { sheet = it } }
                        Column(Modifier.weight(1f), gap) {
                            Contributors(model)
                            Supporters(model)
                        }
                    }
                } else {
                    Community { sheet = it }
                    Contributors(model)
                    Supporters(model)
                }
                Credits()
            }
        }
    }
    when (sheet) {
        Sheet.Changelog -> Changelog(model) { sheet = null }
        Sheet.License -> License(model) { sheet = null }
        Sheet.OpenSource -> OpenSource { sheet = null }
        null -> {}
    }
}

@Composable
private fun Header(model: AboutModel) {
    val context = LocalContext.current
    val logo = remember { context.assets.open("images/favicon.png").use(BitmapFactory::decodeStream).asImageBitmap() }
    var copied by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().padding(vertical = Space.S3), Arrangement.spacedBy(Space.S1), Alignment.CenterHorizontally) {
        Image(logo, null, Modifier.size(72.dp))
        Text(App.name, Modifier.semantics { heading() }, style = Type.Title, textAlign = TextAlign.Center)
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(t("about.version_version", "version" to App.version), color = Ink.Muted)
            IconButton(if (copied) Glyph.Check else Glyph.Copy, t("about.copy_debug_info"), if (copied) Ink.Success else Ink.Muted) {
                context.copyText(model.debugInfo(), t("about.copied_debug_info_to_clipboard"))
                copied = true
            }
        }
        Text(t(App.description), color = Ink.Muted, textAlign = TextAlign.Center)
        Text(model.system, color = Ink.Muted, style = Type.Label, textAlign = TextAlign.Center)
    }
}

@Composable
private fun Titled(glyph: Glyph, title: String, color: androidx.compose.ui.graphics.Color = Ink.Muted) =
    Row(horizontalArrangement = Arrangement.spacedBy(Space.S2), verticalAlignment = Alignment.CenterVertically) {
        GlyphIcon(glyph, 18.dp, color)
        Text(title, Modifier.semantics { heading() }, style = Type.Heading)
    }

@Composable
private fun Donate(wide: Boolean) = Surface {
    val context = LocalContext.current
    Titled(Glyph.Heart, t("about.donate_hero_title"), Ink.Donate)
    Text(t("about.donate_hero_copy"))
    val tiles: @Composable (Modifier) -> Unit = { modifier -> donateLinks.forEach { (caption, site) -> DonateTile(t(caption), site, modifier) { context.openUrl("https://$site") } } }
    if (wide) Row(horizontalArrangement = Arrangement.spacedBy(Space.Control)) { tiles(Modifier.weight(1f)) } else tiles(Modifier.fillMaxWidth())
    Text(t("about.donate_hero_perks"), color = Ink.Muted)
}

@Composable
private fun DonateTile(caption: String, site: String, modifier: Modifier, onClick: () -> Unit) {
    val shape = RoundedCornerShape(Radius.Control)
    Row(
        modifier.clip(shape).background(Ink.Raised).border(1.dp, Ink.Hairline, shape).clickable(role = Role.Button, onClick = onClick).padding(horizontal = Space.S4, vertical = Space.S3),
        Arrangement.spacedBy(Space.S3),
        Alignment.CenterVertically,
    ) {
        GlyphIcon(Glyph.Heart, 22.dp, Ink.Donate)
        Column {
            Text(caption, fontWeight = FontWeight.SemiBold)
            Text(site, color = Ink.Muted, style = Type.Label)
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Flow(content: @Composable () -> Unit) = FlowRow(horizontalArrangement = Arrangement.spacedBy(Space.S2), verticalArrangement = Arrangement.spacedBy(Space.S1)) { content() }

@Composable
private fun Community(onShow: (Sheet) -> Unit) = Surface {
    val context = LocalContext.current
    Titled(Glyph.Users, t("about.community_support"))
    Text(t("about.better_trove_tools_is_built_for_the_comm_e41dba"))
    Flow {
        BttButton(t("about.view_changelog"), { onShow(Sheet.Changelog) }, glyph = Glyph.List)
        BttButton(t("about.app_license_mit"), { onShow(Sheet.License) }, glyph = Glyph.File)
        BttButton(t("native.open_source_licenses"), { onShow(Sheet.OpenSource) }, glyph = Glyph.Code)
        BttButton(t("about.github_repository"), { context.openUrl(REPO) }, glyph = Glyph.Branch)
        BttButton(t("about.join_discord_support"), { context.openUrl(DISCORD) }, glyph = Glyph.Discord)
    }
}

/** The three ways a download can stand, with a retry when it failed. */
@Composable
private fun <T> ColumnScope.Fetched(state: Loaded<T>?, waiting: String, failed: String, onRetry: () -> Unit, content: @Composable ColumnScope.(T) -> Unit) = when (state) {
    null, Loaded.Waiting -> Text(waiting, color = Ink.Muted)
    Loaded.Failed -> {
        Text(failed, color = Ink.DangerText)
        BttButton(t("common.retry"), onRetry, glyph = Glyph.RotateLeft)
    }
    is Loaded.Got -> content(state.value)
}

@Composable
private fun Contributors(model: AboutModel) = Surface {
    Titled(Glyph.Code, t("about.github_contributors"))
    Text(t("about.a_huge_thank_you_to_everyone_who_has_con_6720dc"))
    Fetched(model.contributors, t("about.fetching_contributors"), t("about.failed_to_load_contributors"), model::open) { people ->
        Flow { people.forEach { Person(it, model) } }
    }
}

@Composable
private fun Person(person: Contributor, model: AboutModel) {
    val context = LocalContext.current
    val name = t("native.about.contributions", "login" to person.login, "count" to person.contributions.toString())
    Row(
        Modifier.clip(RoundedCornerShape(Radius.Control)).clickable(role = Role.Button) { context.openUrl(person.url) }.heightIn(min = 48.dp).padding(end = Space.S2)
            .clearAndSetSemantics { contentDescription = name },
        Arrangement.spacedBy(Space.S2),
        Alignment.CenterVertically,
    ) {
        val face = model.faces[person.login]
        val shape = Modifier.size(40.dp).clip(CircleShape).background(Ink.Raised)
        if (face != null) Image(face, null, shape) else Box(shape, Alignment.Center) { GlyphIcon(Glyph.User, 24.dp, Ink.Muted) }
        Text(person.login)
    }
}

@Composable
private fun Supporters(model: AboutModel) = Surface {
    Titled(Glyph.Star, t("about.supporters"))
    Text(t("about.thank_you_to_everyone_supporting_the_pro_5ab5ad"))
    Text(t("about.supporter_perks"), color = Ink.Muted)
    Fetched(model.supporters, t("about.fetching_supporters"), t("native.about.supporters_failed"), model::open) { names ->
        if (names.isEmpty()) Text(t("about.no_supporters_listed_yet"), color = Ink.Muted)
        Flow {
            names.forEach {
                Row(Modifier.padding(end = Space.S1), Arrangement.spacedBy(Space.S1), Alignment.CenterVertically) {
                    GlyphIcon(Glyph.Heart, 12.dp, Ink.Donate)
                    Text(it)
                }
            }
        }
    }
}

@Composable
private fun Credit(name: String, role: String, modifier: Modifier = Modifier) {
    val shape = RoundedCornerShape(Radius.Control)
    Column(Modifier.clip(shape).background(Ink.Page).border(1.dp, Ink.Hairline, shape).then(modifier).padding(horizontal = Space.S3, vertical = Space.S2)) {
        Text(name)
        Text(role, color = Ink.Muted, style = Type.Label)
    }
}

@Composable
private fun Credits() {
    val context = LocalContext.current
    Surface {
        Titled(Glyph.Globe, t("about.translation_contributors"))
        Text(t("about.thank_you_to_the_community_members_helpi_fa816e"))
        Micro(t("about.chinese"))
        Flow { translators.forEach { (name, role) -> Credit(t(name), t(role)) } }
    }
    Surface {
        Titled(Glyph.Box, t("about.packaging"))
        Text(t("about.packaging_intro"))
        Credit("Redhawk18", t("about.nixos_flake_packaging"), Modifier.clickable(role = Role.Button) { context.openUrl(PACKAGER) }.heightIn(min = 48.dp))
    }
    Column(Modifier.fillMaxWidth().padding(Space.S3), Arrangement.spacedBy(Space.S1), Alignment.CenterHorizontally) {
        Text(t("about.created_by_name", "name" to App.author), textAlign = TextAlign.Center)
        Text(t("about.special_thanks_to_trovesaurus_and_all_pr_3e7a4d"), color = Ink.Muted, style = Type.Label, textAlign = TextAlign.Center)
    }
}

@Composable
private fun Changelog(model: AboutModel, onClose: () -> Unit) = BttDialog(t("about.changelog"), Glyph.List, onClose) {
    LaunchedEffect(Unit) { model.openChangelog() }
    val failed = t(if (model.rateLimited) "about.changelog_rate_limited" else "about.changelog_load_failed")
    Fetched(model.changelog, t("about.loading_commits"), failed, model::openChangelog) { releases ->
        if (releases.isEmpty()) Text(t("about.no_commits_found"), color = Ink.Muted)
        LazyColumn {
            releases.forEachIndexed { i, release ->
                item {
                    val version = if (release.version == "Unreleased") t("about.unreleased") else release.version
                    Text(version, Modifier.padding(top = if (i == 0) 0.dp else Space.S4, bottom = Space.S1).semantics { heading() }, style = Type.Heading)
                }
                items(release.commits) { CommitLine(it) }
            }
        }
    }
}

@Composable
private fun CommitLine(commit: Commit) {
    val context = LocalContext.current
    Row(
        Modifier.fillMaxWidth().clickable(role = Role.Button) { context.openUrl(commit.url) }.heightIn(min = 48.dp).padding(vertical = 6.dp),
        Arrangement.spacedBy(Space.S2),
        Alignment.CenterVertically,
    ) {
        Text(commit.hash, color = LocalAccent.current, style = Type.Label, fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Bold)
        Column(verticalArrangement = Arrangement.spacedBy(2.dp), horizontalAlignment = Alignment.Start) {
            commit.prefix?.let { (text, kind) ->
                Badge(
                    text,
                    when (kind) {
                        "feat" -> Ink.Success
                        "fix" -> Ink.DangerText
                        "style", "test" -> Ink.Warning
                        else -> Ink.Muted
                    },
                )
            }
            Text(commit.rest)
        }
    }
}

@Composable
private fun License(model: AboutModel, onClose: () -> Unit) = BttDialog(t("about.app_license"), Glyph.File, onClose) {
    LaunchedEffect(Unit) { model.openLicense() }
    Fetched(model.license, t("about.loading_license"), t("about.failed_to_load_license"), model::openLicense) {
        Text(it.replace("\r\n", "\n").replace(hardWrap, " "), Modifier.verticalScroll(rememberScrollState()), fontFamily = FontFamily.Monospace, style = Type.Body.copy(hyphens = Hyphens.None))
    }
}

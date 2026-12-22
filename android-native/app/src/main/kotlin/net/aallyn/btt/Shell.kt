package net.aallyn.btt

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.Text
import androidx.compose.material3.VerticalDivider
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import net.aallyn.btt.about.AboutScreen
import net.aallyn.btt.calculators.CalculatorsScreen
import net.aallyn.btt.clock.GlobalTimes
import net.aallyn.btt.clock.ServerClock
import net.aallyn.btt.feedback.FeedbackDialog
import net.aallyn.btt.gems.GemsScreen
import net.aallyn.btt.home.HomeModel
import net.aallyn.btt.home.HomeScreen
import net.aallyn.btt.settings.SettingsScreen
import net.aallyn.btt.settings.SettingsTab
import net.aallyn.btt.ui.BttButton
import net.aallyn.btt.ui.ButtonKind
import net.aallyn.btt.ui.Glyph
import net.aallyn.btt.ui.GlyphIcon
import net.aallyn.btt.ui.IconButton
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.LocalAccent
import net.aallyn.btt.ui.Micro
import net.aallyn.btt.ui.Radius
import net.aallyn.btt.ui.Select
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Type

/** `key` is the web app's name for the screen. */
enum class Screen(val key: String, val title: String, val glyph: Glyph) {
    Home("home", "nav.home", Glyph.Home),
    Gems("gems_and_builds", "nav.gems_and_builds", Glyph.Gem),
    Calculators("calculators", "nav.calculators", Glyph.Calculator),
    Settings("settings", "nav.settings", Glyph.Gear),
    About("about", "nav.about", Glyph.Heart),
}

private const val DOCS = "https://trove.aallyn.net/documentation"
private const val LOG_HINT = "hint_request_log_v1"
private val WIDE = 900.dp

/** What the menu opens over the page. */
private enum class Panel { Requests, Feedback, Times }

@Composable
fun Shell(onShown: () -> Unit) {
    var screen by rememberSaveable { mutableStateOf(Screen.Home) }
    var panel by rememberSaveable { mutableStateOf<Panel?>(null) }
    val drawer = rememberDrawerState(DrawerValue.Closed)
    val scope = rememberCoroutineScope()

    val open = { next: Screen ->
        if (next != Screen.Home) HomeModel.countVisit(next.key)
        screen = next
    }

    BackHandler(screen != Screen.Home && !drawer.isOpen) { screen = Screen.Home }
    LifecycleStartEffect(Unit) {
        Core.live(true)
        onStopOrDispose { Core.live(false) }
    }
    var shown by remember { mutableStateOf(false) }
    val pageShown = {
        shown = true
        onShown()
    }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(shown, lifecycle) { if (shown) lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) { App.updates.watch() } }
    LaunchedEffect(shown) {
        if (!shown || Settings.pref(LOG_HINT) == "dismissed") return@LaunchedEffect
        delay(900)
        Settings.setPref(LOG_HINT, "dismissed")
        Notices.show(t("app.the_requests_button_shows_every_external_035e62"), action = t("app.view") to { panel = Panel.Requests })
    }

    when (panel) {
        Panel.Requests -> RequestLog { panel = null }
        Panel.Feedback -> FeedbackDialog(App.feedback) { panel = null }
        Panel.Times -> GlobalTimes { panel = null }
        null -> {}
    }

    BoxWithConstraints(Modifier.fillMaxSize().background(Ink.Page)) {
        val wide = maxWidth >= WIDE
        LaunchedEffect(wide) { if (wide) drawer.close() }
        val page: @Composable (Modifier) -> Unit = { modifier ->
            Box(modifier) {
                when (screen) {
                    Screen.Home -> HomeScreen(App.home, pageShown, open)
                    Screen.Calculators -> CalculatorsScreen(App.calculators, pageShown)
                    Screen.Gems -> GemsScreen(App.gems, pageShown)
                    Screen.Settings -> SettingsScreen(App.settings, pageShown)
                    Screen.About -> AboutScreen(App.about, pageShown)
                }
            }
        }
        if (wide) {
            Row(Modifier.fillMaxSize()) {
                Sidebar(
                    true,
                    screen,
                    open,
                    { panel = it },
                    Modifier.fillMaxHeight().background(Ink.Panel)
                        .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Start + WindowInsetsSides.Vertical)).width(280.dp),
                )
                VerticalDivider(color = Ink.Hairline)
                page(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.End + WindowInsetsSides.Vertical)))
            }
        } else {
            ModalNavigationDrawer(
                drawerState = drawer,
                gesturesEnabled = drawer.isOpen,
                scrimColor = Color.Black.copy(alpha = 0.6f),
                drawerContent = {
                    ModalDrawerSheet(drawer, Modifier.width(280.dp), drawerShape = RectangleShape, drawerContainerColor = Ink.Panel, drawerContentColor = Ink.Text) {
                        Sidebar(
                            drawer.targetValue == DrawerValue.Open,
                            screen,
                            {
                                open(it)
                                scope.launch { drawer.close() }
                            },
                            {
                                panel = it
                                scope.launch { drawer.close() }
                            },
                            Modifier.fillMaxSize(),
                        )
                    }
                },
            ) {
                Column(Modifier.fillMaxSize()) {
                    TopBar(t(screen.title)) { scope.launch { drawer.open() } }
                    val rest = WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom)
                    page(Modifier.fillMaxSize().windowInsetsPadding(rest).consumeWindowInsets(rest))
                }
            }
        }
        NoticeBar(Modifier.align(Alignment.BottomCenter).safeDrawingPadding())
    }
}

@Composable
private fun TopBar(title: String, onMenu: () -> Unit) {
    val shape = RoundedCornerShape(Radius.Control)
    Column(Modifier.background(Ink.Panel)) {
        Row(
            Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Top)).fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = Space.S2),
            Arrangement.spacedBy(Space.S2),
            Alignment.CenterVertically,
        ) {
            Box(
                Modifier.minimumInteractiveComponentSize().size(38.dp).clip(shape).background(Color.Black.copy(alpha = 0.22f)).border(1.dp, Color.White.copy(alpha = 0.09f), shape)
                    .clickable(role = Role.Button, onClick = onMenu),
                Alignment.Center,
            ) { GlyphIcon(Glyph.Bars, 18.dp, Ink.Text, t("app.open_menu")) }
            Text(title, style = Type.Heading)
        }
        HorizontalDivider(color = Ink.Hairline)
    }
}

@Composable
private fun Sidebar(visible: Boolean, current: Screen, onSelect: (Screen) -> Unit, onPanel: (Panel) -> Unit, modifier: Modifier = Modifier) = Column(modifier) {
    val context = LocalContext.current
    Row(Modifier.padding(start = Space.S4, end = Space.S1, top = Space.S3, bottom = Space.S3), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(App.name, style = Type.Heading)
            Text("v${App.version}", color = Ink.Muted, style = Type.Label)
        }
        IconButton(Glyph.Refresh, t("app.check_for_updates"), if (App.updates.checking) LocalAccent.current else Ink.Muted) { App.updates.checkNow() }
        IconButton(Glyph.List, t("app.external_request_log"), if (Requests.busy) LocalAccent.current else Ink.Muted) { onPanel(Panel.Requests) }
    }
    HorizontalDivider(color = Ink.Hairline)
    BoxWithConstraints(Modifier.weight(1f)) {
        Column(Modifier.verticalScroll(rememberScrollState()).heightIn(min = maxHeight), Arrangement.SpaceBetween) {
            Column(Modifier.padding(Space.S3), Arrangement.spacedBy(Space.S1)) {
                Screen.entries.filter { it != Screen.About && it != Screen.Settings }.forEach { NavItem(it.glyph, t(it.title), it == current) { onSelect(it) } }
            }
            Column {
                HorizontalDivider(color = Ink.Hairline)
                Column(Modifier.padding(Space.S3), Arrangement.spacedBy(Space.S2)) {
                    App.updates.found?.let { update ->
                        BttButton(t("app.update_v_version", "version" to update.version.text), { context.openUrl(update.url) }, Modifier.fillMaxWidth(), Glyph.Download, ButtonKind.Primary)
                    }
                    Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                        IconButton(Glyph.Bell, t("settings.notifications")) {
                            App.settings.select(SettingsTab.Notifications)
                            onSelect(Screen.Settings)
                        }
                        IconButton(Screen.Settings.glyph, t(Screen.Settings.title), if (current == Screen.Settings) LocalAccent.current else Ink.Muted) { onSelect(Screen.Settings) }
                        IconButton(Glyph.Book, t("nav.documentation")) { context.openUrl(DOCS) }
                        IconButton(Glyph.Comment, t("feedback.button_title")) { onPanel(Panel.Feedback) }
                    }
                    NavItem(Screen.About.glyph, t("nav.donate"), current == Screen.About, Ink.Donate) { onSelect(Screen.About) }
                    LanguagePicker(visible, Modifier)
                    ServerClock(visible) { onPanel(Panel.Times) }
                }
            }
        }
    }
}

@Composable
private fun NavItem(glyph: Glyph, name: String, on: Boolean, hue: Color? = null, onClick: () -> Unit) {
    val accent = hue ?: LocalAccent.current
    val shape = RoundedCornerShape(Radius.Control)
    val fill = if (on) Brush.horizontalGradient(listOf(accent.copy(alpha = 0.30f), accent.copy(alpha = 0.14f))) else Brush.horizontalGradient(listOf(Color.Transparent, Color.Transparent))
    val ink = if (on) Color.White else hue ?: Ink.Muted
    Row(
        Modifier.fillMaxWidth().clip(shape).background(fill).border(1.dp, if (on) accent.copy(alpha = 0.28f) else Color.Transparent, shape)
            .selectable(on, role = Role.Tab, onClick = onClick).heightIn(min = 48.dp).padding(horizontal = 14.dp, vertical = Space.S2),
        Arrangement.spacedBy(Space.S3),
        Alignment.CenterVertically,
    ) {
        GlyphIcon(glyph, 18.dp, ink)
        Text(name, color = ink, fontWeight = FontWeight.SemiBold)
    }
}

@Composable
private fun LanguagePicker(visible: Boolean, modifier: Modifier) {
    val assets = LocalContext.current.assets
    var languages by remember { mutableStateOf(emptyList<Pair<String, String>>()) }
    LaunchedEffect(visible) { if (visible) languages = Strings.available(assets) }
    Column(modifier, Arrangement.spacedBy(Space.S1)) {
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            Micro(t("app.language"))
            GlyphIcon(Glyph.Globe, 14.dp, Ink.Muted)
        }
        Select(t("app.language"), languages.ifEmpty { listOf(Strings.current) }, Strings.language, { App.setLanguage(assets, it) }, Modifier.fillMaxWidth())
    }
}

@Composable
private fun NoticeBar(modifier: Modifier) {
    val notice = Notices.current ?: return
    LaunchedEffect(notice) {
        delay(if (notice.error) 8000 else if (notice.action != null) 7000 else 3000)
        Notices.dismiss(notice)
    }
    val hue = if (notice.error) Ink.Danger else Ink.Success
    val shape = RoundedCornerShape(Radius.Control)
    Row(
        modifier.padding(Space.S4).clip(shape).background(Ink.Panel).background(hue.copy(alpha = 0.16f)).border(1.dp, hue.copy(alpha = 0.45f), shape)
            .clickable { Notices.dismiss(notice) }.padding(horizontal = Space.S4, vertical = if (notice.action == null) Space.S3 else Space.S1),
        Arrangement.spacedBy(Space.S3),
        Alignment.CenterVertically,
    ) {
        Text(notice.text, Modifier.weight(1f, fill = false).semantics { liveRegion = LiveRegionMode.Polite }, color = if (notice.error) Ink.DangerText else Ink.Success)
        notice.action?.let { (name, run) ->
            BttButton(name, {
                Notices.dismiss(notice)
                run()
            })
        }
    }
}

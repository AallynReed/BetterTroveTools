package net.aallyn.btt.gems

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CoroutineScope
import net.aallyn.btt.Settings
import net.aallyn.btt.t
import net.aallyn.btt.ui.Glyph
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.TabItem
import net.aallyn.btt.ui.TabRow
import org.json.JSONObject

enum class GemsTab(val key: String, val glyph: Glyph, val title: String) {
    Builds("gem-builds", Glyph.Gem, "gems_and_builds.gem_builds"),
    Star("star-chart", Glyph.Star, "common.star_chart"),
    Evaluator("gem-evaluator", Glyph.Search, "common.gem_evaluator"),
    Simulator("gem-simulator", Glyph.Cubes, "gems_and_builds.gem_simulator"),
}

class GemsModel(scope: CoroutineScope) {
    var tab by mutableStateOf(saved())
        private set

    val builds by lazy { BuildsModel(scope) }
    val star by lazy { StarModel(scope) }
    val evaluator by lazy { EvaluatorModel(scope) }
    val simulator by lazy { SimulatorModel(scope) }

    fun select(next: GemsTab) {
        tab = next
        Settings.setPref(STATE_KEY, JSONObject().put("activeTab", next.key))
    }

    private companion object {
        const val STATE_KEY = "state_gems_and_builds"

        fun saved(): GemsTab {
            val key = (Settings.pref(STATE_KEY) as? JSONObject)?.text("activeTab")
            return GemsTab.entries.firstOrNull { it.key == key } ?: GemsTab.Builds
        }
    }
}

@Composable
fun GemsScreen(model: GemsModel, onShown: () -> Unit) {
    LaunchedEffect(Unit) { onShown() }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val narrow = maxWidth < 600.dp
        Column {
            val tabs = GemsTab.entries.map { TabItem(it.key, it.glyph, t(it.title)) }
            Box(Modifier.padding(horizontal = if (narrow) Space.S2 else Space.Surface, vertical = Space.S2)) {
                TabRow(tabs, model.tab.key, { key -> model.select(GemsTab.entries.first { it.key == key }) }, narrow, if (narrow) Modifier.fillMaxWidth() else Modifier)
            }
            when (model.tab) {
                GemsTab.Builds -> BuildsScreen(model.builds)
                GemsTab.Star -> StarScreen(model.star)
                GemsTab.Evaluator -> EvaluatorScreen(model.evaluator)
                GemsTab.Simulator -> SimulatorScreen(model.simulator)
            }
        }
    }
}

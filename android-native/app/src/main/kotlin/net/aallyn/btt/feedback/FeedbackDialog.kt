package net.aallyn.btt.feedback

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import kotlinx.coroutines.delay
import net.aallyn.btt.t
import net.aallyn.btt.ui.BttButton
import net.aallyn.btt.ui.BttDialog
import net.aallyn.btt.ui.ButtonKind
import net.aallyn.btt.ui.FieldBox
import net.aallyn.btt.ui.Glyph
import net.aallyn.btt.ui.GlyphIcon
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.Labelled
import net.aallyn.btt.ui.Select
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Type
import net.aallyn.btt.ui.Well
import androidx.compose.ui.unit.dp

@Composable
fun FeedbackDialog(model: FeedbackModel, onClose: () -> Unit) {
    DisposableEffect(model) {
        model.opened()
        onDispose(model::closed)
    }
    LaunchedEffect(model.status) {
        if (model.status?.tone == Tone.Good) {
            delay(1500)
            onClose()
        }
    }
    BttDialog(
        t("feedback.title"),
        Glyph.Comment,
        onClose,
        actions = {
            model.status?.let { Text(it.text, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, color = it.tone.ink()) }
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(Space.S2, Alignment.End)) {
                BttButton(t("common.cancel"), onClose)
                BttButton(t("feedback.submit"), model::send, glyph = Glyph.Send, kind = ButtonKind.Primary, enabled = !model.sending)
            }
        },
    ) {
        Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(Space.S2)) {
            Well(edge = Ink.Warning.copy(alpha = 0.45f)) {
                Row(horizontalArrangement = Arrangement.spacedBy(Space.S2)) {
                    GlyphIcon(Glyph.Warning, 18.dp, Ink.Warning)
                    Column {
                        Text(t("feedback.scope_title"), fontWeight = FontWeight.Bold)
                        Text(t("feedback.scope_body"), color = Ink.Muted, style = Type.Label)
                    }
                }
            }
            Text(t("feedback.intro"))
            val categories = listOf("general", "bug", "feature").map { it to t("feedback.category_$it") }
            Labelled(t("feedback.category_label")) { Select(t("feedback.category_label"), categories, model.category, { model.category = it }, Modifier.fillMaxWidth()) }
            Labelled(t("feedback.message_label"), value = "${model.message.length} / $LONGEST") {
                val name = t("feedback.message_label")
                FieldBox(model.message, model::type, Modifier.fillMaxWidth().semantics { contentDescription = name }, t("feedback.message_placeholder"), lines = 5)
            }
            Labelled(t("feedback.contact_label")) {
                val name = t("feedback.contact_label")
                FieldBox(model.contact, model::typeContact, Modifier.fillMaxWidth().semantics { contentDescription = name }, t("feedback.contact_placeholder"))
            }
            Text(t("feedback.contact_hint"), color = Ink.Muted, style = Type.Label)
            Text(t("feedback.attachments_android_unsupported"), color = Ink.Muted, style = Type.Label)
        }
    }
}

private fun Tone.ink() = when (this) {
    Tone.Info -> Ink.Muted
    Tone.Good -> Ink.Success
    Tone.Bad -> Ink.DangerText
}

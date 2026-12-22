package net.aallyn.btt

import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import net.aallyn.btt.ui.BttButton
import net.aallyn.btt.ui.BttTheme
import net.aallyn.btt.ui.ButtonKind
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Type

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(SystemBarStyle.dark(Color.TRANSPARENT), SystemBarStyle.dark(Color.TRANSPARENT))
        App.start(this)
        Strings.applyLocale()
        setContent {
            BttTheme {
                when (val phase = App.phase) {
                    App.Phase.Loading -> {}
                    App.Phase.Ready -> Shell(onShown = ::reportFullyDrawn)
                    is App.Phase.ImportFailed -> Trouble(stringResource(R.string.import_failed), phase.cause) {
                        BttButton(stringResource(R.string.start_without), { App.startWithoutImport(this@MainActivity) })
                    }
                    is App.Phase.Failed -> Trouble(stringResource(R.string.start_failed), phase.cause)
                }
            }
        }
    }

    @Composable
    private fun Trouble(title: String, cause: Throwable, more: @Composable () -> Unit = {}) =
        Column(Modifier.safeDrawingPadding().padding(Space.S4), Arrangement.spacedBy(Space.S3)) {
            Text(title, style = Type.Heading)
            Text(cause.message ?: cause.toString(), color = Ink.DangerText)
            BttButton(stringResource(R.string.try_again), { App.start(this@MainActivity) }, kind = ButtonKind.Primary)
            more()
        }

    /** Reminders reach two weeks ahead, and Android's permissions can change while the app is away. */
    override fun onResume() {
        super.onResume()
        if (App.phase == App.Phase.Ready) App.reminders.sync()
    }

    override fun onStop() {
        super.onStop()
        Settings.flush()
    }
}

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
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import net.aallyn.btt.ui.BttButton
import net.aallyn.btt.ui.BttTheme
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
                    is App.Phase.Failed -> Column(Modifier.safeDrawingPadding().padding(Space.S4), Arrangement.spacedBy(Space.S3)) {
                        Text(stringResource(R.string.start_failed), style = Type.Heading)
                        Text(phase.cause.message ?: phase.cause.toString(), color = Ink.DangerText)
                        BttButton(stringResource(R.string.try_again), { App.start(this@MainActivity) })
                    }
                }
            }
        }
    }

    override fun onStop() {
        super.onStop()
        Settings.flush()
    }
}

package net.aallyn.btt.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

/** The desktop shell's line icons (native/src/ui/icons.rs): a 24 unit grid and one stroke weight. */
enum class Glyph(path: String) {
    Bars("M4 6h16M4 12h16M4 18h16"),
    Gem("M6.5 3.5h11L21.5 9 12 20.5 2.5 9zM2.5 9h19M9 3.5L12 9l3-5.5M12 20.5L9 9M12 20.5L15 9"),
    Calculator("M6 2.5h12v19H6zM9 6.5h6M9 11h.01M12 11h.01M15 11h.01M9 14.5h.01M12 14.5h.01M15 14.5h.01M9 18h6"),
    Heart("M12 20s-7.5-4.6-9.2-9.3A4.6 4.6 0 0 1 12 7.6a4.6 4.6 0 0 1 9.2 3.1C19.5 15.4 12 20 12 20z"),
    RotateLeft("M4 4v5h5M4.6 9A8 8 0 1 1 12 20"),
    Close("M6 6l12 12M18 6L6 18"),
    Globe("M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0zM3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"),
    ChevronDown("M5 9l7 7 7-7"),
    Check("M4.5 12.5l5 5 10-11"),
    Star("M12 3l2.8 5.9 6.2.8-4.6 4.3 1.2 6.2L12 17.2 6.4 20.2l1.2-6.2L3 9.7l6.2-.8z"),
    Crown("M3.5 8l4 4 4.5-6.5 4.5 6.5 4-4-2 10.5h-13zM5.5 20.5h13"),
    Sun("M8 12a4 4 0 1 0 8 0a4 4 0 1 0 -8 0zM12 2.5v2.5M12 19v2.5M2.5 12H5M19 12h2.5M5.3 5.3l1.8 1.8M16.9 16.9l1.8 1.8M5.3 18.7l1.8-1.8M16.9 7.1l1.8-1.8"),
    Warning("M12 3.5l9.5 16.5h-19zM12 10v4.5M12 17.5h.01"),
    Burst("M12 2.5l2 5.5 5.5-2-2 5.5 5 2.5-5.5 2 2 5.5-5.5-2L12 21.5 10 16l-5.5 2 2-5.5-5-2.5 5.5-2-2-5.5 5.5 2z"),
    ;

    val vector: ImageVector by lazy {
        ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f)
            .addPath(addPathNodes(path), stroke = SolidColor(Color.White), strokeLineWidth = 1.8f, strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round)
            .build()
    }
}

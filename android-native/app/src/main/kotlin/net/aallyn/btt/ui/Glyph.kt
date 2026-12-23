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
    Bell("M6 16v-5a6 6 0 0 1 12 0v5l1.5 2h-15zM10 20.5a2 2 0 0 0 4 0"),
    Gear("M9 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0zM5.5 12a6.5 6.5 0 1 0 13 0a6.5 6.5 0 1 0 -13 0zM12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5.3 5.3l2.1 2.1M16.6 16.6l2.1 2.1M5.3 18.7l2.1-2.1M16.6 7.4l2.1-2.1"),
    Gem("M6.5 3.5h11L21.5 9 12 20.5 2.5 9zM2.5 9h19M9 3.5L12 9l3-5.5M12 20.5L9 9M12 20.5L15 9"),
    Calculator("M6 2.5h12v19H6zM9 6.5h6M9 11h.01M12 11h.01M15 11h.01M9 14.5h.01M12 14.5h.01M15 14.5h.01M9 18h6"),
    Heart("M12 20s-7.5-4.6-9.2-9.3A4.6 4.6 0 0 1 12 7.6a4.6 4.6 0 0 1 9.2 3.1C19.5 15.4 12 20 12 20z"),
    RotateLeft("M4 4v5h5M4.6 9A8 8 0 1 1 12 20"),
    Refresh("M20 5v5h-5M4 19v-5h5M18.4 10A7 7 0 0 0 5.6 8.5M5.6 14a7 7 0 0 0 12.8 1.5"),
    Comment("M4 4.5h16v11.5H9.5L4 20zM8.5 10.3h.01M12 10.3h.01M15.5 10.3h.01"),
    Send("M3 11l18-8-7 18-3-7zM11 14L21 3"),
    Close("M6 6l12 12M18 6L6 18"),
    Globe("M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0zM3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"),
    ArrowUp("M12 19.5V5M5.5 11.5L12 5l6.5 6.5"),
    ArrowDown("M12 4.5V19M5.5 12.5L12 19l6.5-6.5"),
    Clock("M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0zM12 7v5l3.5 2"),
    Calendar("M3.5 5.5h17v15h-17zM3.5 10h17M8 3v5M16 3v5"),
    External("M14 4h6v6M20 4l-9 9M18 14v6H4V6h6"),
    Gift("M3.5 8.5h17v4h-17zM5 12.5V21h14v-8.5M12 8.5V21M12 8.5C10.5 4 6 4.5 7 7c.6 1.4 3 1.5 5 1.5M12 8.5c1.5-4.5 6-4 5-1.5-.6 1.4-3 1.5-5 1.5"),
    Paw("M12 12.5c-3 0-5.5 3.3-5.5 5.4 0 1.6 1.4 2.1 2.6 2.1 1.1 0 1.8-.7 2.9-.7s1.8.7 2.9.7c1.2 0 2.6-.5 2.6-2.1 0-2.1-2.5-5.4-5.5-5.4zM3.3 10a1.7 1.7 0 1 0 3.4 0a1.7 1.7 0 1 0 -3.4 0zM7.3 5.5a1.7 1.7 0 1 0 3.4 0a1.7 1.7 0 1 0 -3.4 0zM13.3 5.5a1.7 1.7 0 1 0 3.4 0a1.7 1.7 0 1 0 -3.4 0zM17.3 10a1.7 1.7 0 1 0 3.4 0a1.7 1.7 0 1 0 -3.4 0z"),
    Image("M3.5 4.5h17v15h-17zM3.5 16l5-5 4 4 3-3 5 5M14 8.5a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0 -3 0z"),
    Book("M3.5 4.5H9a3 3 0 0 1 3 3v13a2.5 2.5 0 0 0-2.5-2.5h-6zM20.5 4.5H15a3 3 0 0 0-3 3v13a2.5 2.5 0 0 1 2.5-2.5h6z"),
    Home("M3.5 11.5L12 4l8.5 7.5M5.5 10v10.5h13V10M10 20.5v-6h4v6"),
    ChevronDown("M5 9l7 7 7-7"),
    Check("M4.5 12.5l5 5 10-11"),
    Star("M12 3l2.8 5.9 6.2.8-4.6 4.3 1.2 6.2L12 17.2 6.4 20.2l1.2-6.2L3 9.7l6.2-.8z"),
    Crown("M3.5 8l4 4 4.5-6.5 4.5 6.5 4-4-2 10.5h-13zM5.5 20.5h13"),
    Sun("M8 12a4 4 0 1 0 8 0a4 4 0 1 0 -8 0zM12 2.5v2.5M12 19v2.5M2.5 12H5M19 12h2.5M5.3 5.3l1.8 1.8M16.9 16.9l1.8 1.8M5.3 18.7l1.8-1.8M16.9 7.1l1.8-1.8"),
    Warning("M12 3.5l9.5 16.5h-19zM12 10v4.5M12 17.5h.01"),
    Burst("M12 2.5l2 5.5 5.5-2-2 5.5 5 2.5-5.5 2 2 5.5-5.5-2L12 21.5 10 16l-5.5 2 2-5.5-5-2.5 5.5-2-2-5.5 5.5 2z"),
    Users("M5.5 8a3.5 3.5 0 1 0 7 0a3.5 3.5 0 1 0 -7 0zM2.5 20c.8-3.5 3.4-5.5 6.5-5.5s5.7 2 6.5 5.5M16 4.8a3.5 3.5 0 0 1 0 6.4M18 14.8c1.8.8 3 2.6 3.5 5.2"),
    User("M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0zM9 10a3 3 0 1 0 6 0a3 3 0 1 0 -6 0zM6.5 18.5c1.4-1.9 3.3-3 5.5-3s4.1 1.1 5.5 3"),
    File("M14 3.5H6v17h12V7.5zM14 3.5v4h4"),
    Copy("M9 9h11v11H9zM5 15H4V4h11v1"),
    Discord("M8.5 5.5a14 14 0 0 0-4 1.3C2.4 10 1.9 13.2 2.1 16.3a14 14 0 0 0 4.6 2.3l1.1-1.7M15.5 5.5a14 14 0 0 1 4 1.3c2.1 3.2 2.6 6.4 2.4 9.5a14 14 0 0 1-4.6 2.3l-1.1-1.7M6.5 16.5c3.5 1.7 7.5 1.7 11 0M7.5 7.5c3-1.2 6-1.2 9 0M7.7 12.5a1.3 1.3 0 1 0 2.6 0a1.3 1.3 0 1 0 -2.6 0zM13.7 12.5a1.3 1.3 0 1 0 2.6 0a1.3 1.3 0 1 0 -2.6 0z"),
    List("M8.5 6h12M8.5 12h12M8.5 18h12M3.5 6h.01M3.5 12h.01M3.5 18h.01"),
    Code("M8.5 7L3.5 12l5 5M15.5 7l5 5-5 5M13.5 4.5l-3 15"),
    Branch("M5 5.5a2 2 0 1 0 4 0a2 2 0 1 0 -4 0zM5 18.5a2 2 0 1 0 4 0a2 2 0 1 0 -4 0zM15 7.5a2 2 0 1 0 4 0a2 2 0 1 0 -4 0zM7 7.5v9M17 9.5c0 4-10 3-10 7"),
    Box("M3.5 8l8.5-4 8.5 4v8.5L12 20.5l-8.5-4zM3.5 8l8.5 4 8.5-4M12 12v8.5"),
    Cubes("M12 3l8 4.5v9L12 21l-8-4.5v-9zM4 7.5l8 4.5 8-4.5M12 12v9"),
    Pen("M4 20l1-4.5L16 4.5l3.5 3.5L8.5 19zM13.5 7l3.5 3.5"),
    Trash("M4 7h16M9 7V4h6v3M6 7l1 13.5h10L18 7M10 11v6M14 11v6"),
    Plus("M12 5v14M5 12h14"),
    Sliders("M4 6h9M17 6h3M4 12h3M11 12h9M4 18h11M19 18h1M13 6a2 2 0 1 0 4 0a2 2 0 1 0 -4 0zM7 12a2 2 0 1 0 4 0a2 2 0 1 0 -4 0zM15 18a2 2 0 1 0 4 0a2 2 0 1 0 -4 0z"),
    Search("M4.5 11a6.5 6.5 0 1 0 13 0a6.5 6.5 0 1 0 -13 0zM16 16l4.5 4.5"),
    ZoomIn("M4.5 11a6.5 6.5 0 1 0 13 0a6.5 6.5 0 1 0 -13 0zM16 16l4.5 4.5M8 11h6M11 8v6"),
    ZoomOut("M4.5 11a6.5 6.5 0 1 0 13 0a6.5 6.5 0 1 0 -13 0zM16 16l4.5 4.5M8 11h6"),
    Expand("M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5"),
    ChevronRight("M9 5l7 7-7 7"),
    ChevronLeft("M15 5l-7 7 7 7"),
    Download("M12 4v11M7.5 10.5L12 15l4.5-4.5M4.5 19.5h15"),
    Import("M14 3.5H6v17h12V7.5zM14 3.5v4h4M12 10.5v6M9.5 14l2.5 2.5 2.5-2.5"),
    Info("M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0zM12 11v5.5M12 7.5h.01"),
    CircleCheck("M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0zM8 12.5l3 3 5-6"),
    YouTube("M6.5 5h11a4 4 0 0 1 4 4v6a4 4 0 0 1 -4 4h-11a4 4 0 0 1 -4 -4v-6a4 4 0 0 1 4 -4zM10 9l5.2 3-5.2 3z"),
    Twitch("M6.5 3h13.5v10l-4.5 4.5H12L8.5 21v-3.5H4V5.5zM11.5 7.5v4.5M16 7.5v4.5"),
    Bilibili("M6 7h12a3 3 0 0 1 3 3v7a3 3 0 0 1 -3 3h-12a3 3 0 0 1 -3 -3v-7a3 3 0 0 1 3 -3zM8 3.5L11 7M16 3.5L13 7M8.5 12v2M15.5 12v2"),
    ;

    val vector: ImageVector by lazy {
        ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f)
            .addPath(addPathNodes(path), stroke = SolidColor(Color.White), strokeLineWidth = 1.8f, strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round)
            .build()
    }
}

//! Line icons drawn for this shell on a 24px grid, one stroke weight, tinted at render time.

use std::sync::OnceLock;

use iced::widget::svg::Handle;

macro_rules! icons {
    ($($name:ident => $body:literal,)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Icon { $($name),* }

        const ALL: &[Icon] = &[$(Icon::$name),*];

        fn body(icon: Icon) -> &'static str {
            match icon { $(Icon::$name => $body),* }
        }
    };
}

icons! {
    Bars => r#"<path d="M4 6h16M4 12h16M4 18h16"/>"#,
    House => r#"<path d="M3 11l9-7 9 7M5 9.5V20h5v-6h4v6h5V9.5"/>"#,
    Cubes => r#"<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9zM4 7.5l8 4.5 8-4.5M12 12v9"/>"#,
    Toolbox => r#"<path d="M3 9h18v10H3zM8 9V6h8v3M3 13h7M14 13h7M10 12h4v3h-4z"/>"#,
    FolderTree => r#"<path d="M5 3v15h5M5 8h5M11 5h3l1.5 1.5H20V10h-9zM11 15h3l1.5 1.5H20V20h-9z"/>"#,
    Gem => r#"<path d="M6.5 3.5h11L21.5 9 12 20.5 2.5 9zM2.5 9h19M9 3.5L12 9l3-5.5M12 20.5L9 9M12 20.5L15 9"/>"#,
    Calculator => r#"<path d="M6 2.5h12v19H6zM9 6.5h6M9 11h.01M12 11h.01M15 11h.01M9 14.5h.01M12 14.5h.01M15 14.5h.01M9 18h6"/>"#,
    Paw => r#"<path d="M12 12.5c-3 0-5.5 3.3-5.5 5.4 0 1.6 1.4 2.1 2.6 2.1 1.1 0 1.8-.7 2.9-.7s1.8.7 2.9.7c1.2 0 2.6-.5 2.6-2.1 0-2.1-2.5-5.4-5.5-5.4z"/><circle cx="5" cy="10" r="1.7"/><circle cx="9" cy="5.5" r="1.7"/><circle cx="15" cy="5.5" r="1.7"/><circle cx="19" cy="10" r="1.7"/>"#,
    User => r#"<circle cx="12" cy="12" r="9"/><circle cx="12" cy="10" r="3"/><path d="M6.5 18.5c1.4-1.9 3.3-3 5.5-3s4.1 1.1 5.5 3"/>"#,
    Users => r#"<circle cx="9" cy="8" r="3.5"/><path d="M2.5 20c.8-3.5 3.4-5.5 6.5-5.5s5.7 2 6.5 5.5M16 4.8a3.5 3.5 0 0 1 0 6.4M18 14.8c1.8.8 3 2.6 3.5 5.2"/>"#,
    Bell => r#"<path d="M6 16v-5a6 6 0 0 1 12 0v5l1.5 2h-15zM10 20.5a2 2 0 0 0 4 0"/>"#,
    Gear => r#"<circle cx="12" cy="12" r="3"/><circle cx="12" cy="12" r="6.5"/><path d="M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5.3 5.3l2.1 2.1M16.6 16.6l2.1 2.1M5.3 18.7l2.1-2.1M16.6 7.4l2.1-2.1"/>"#,
    Book => r#"<path d="M3.5 4.5H9a3 3 0 0 1 3 3v13a2.5 2.5 0 0 0-2.5-2.5h-6zM20.5 4.5H15a3 3 0 0 0-3 3v13a2.5 2.5 0 0 1 2.5-2.5h6z"/>"#,
    Comment => r#"<path d="M4 4.5h16v11.5H9.5L4 20zM8.5 10.3h.01M12 10.3h.01M15.5 10.3h.01"/>"#,
    Heart => r#"<path d="M12 20s-7.5-4.6-9.2-9.3A4.6 4.6 0 0 1 12 7.6a4.6 4.6 0 0 1 9.2 3.1C19.5 15.4 12 20 12 20z"/>"#,
    Folder => r#"<path d="M3 5h6l2 2h10v12.5H3z"/>"#,
    FolderOpen => r#"<path d="M3 18.5V5h6l2 2h7.5v3M3 18.5l2.6-8.5h15.9l-2.6 8.5z"/>"#,
    File => r#"<path d="M14 3.5H6v17h12V7.5zM14 3.5v4h4"/>"#,
    Archive => r#"<path d="M3.5 4.5h17v4h-17zM5 8.5v11h14v-11M10 12h4"/>"#,
    Pen => r#"<path d="M4 20l1-4.5L16 4.5l3.5 3.5L8.5 19zM13.5 7l3.5 3.5"/>"#,
    Trash => r#"<path d="M4 7h16M9 7V4h6v3M6 7l1 13.5h10L18 7M10 11v6M14 11v6"/>"#,
    Plus => r#"<path d="M12 5v14M5 12h14"/>"#,
    RotateLeft => r#"<path d="M4 4v5h5M4.6 9A8 8 0 1 1 12 20"/>"#,
    Refresh => r#"<path d="M20 5v5h-5M4 19v-5h5M18.4 10A7 7 0 0 0 5.6 8.5M5.6 14a7 7 0 0 0 12.8 1.5"/>"#,
    Send => r#"<path d="M3 11l18-8-7 18-3-7zM11 14L21 3"/>"#,
    Copy => r#"<path d="M9 9h11v11H9zM5 15H4V4h11v1"/>"#,
    Paste => r#"<path d="M8.5 4.5h7v3h-7zM8.5 6H5.5v14.5h13V6h-3"/>"#,
    Sliders => r#"<path d="M4 6h9M17 6h3M4 12h3M11 12h9M4 18h11M19 18h1"/><circle cx="15" cy="6" r="2"/><circle cx="9" cy="12" r="2"/><circle cx="17" cy="18" r="2"/>"#,
    Close => r#"<path d="M6 6l12 12M18 6L6 18"/>"#,
    Globe => r#"<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/>"#,
    Search => r#"<circle cx="11" cy="11" r="6.5"/><path d="M16 16l4.5 4.5"/>"#,
    Grip => r#"<circle cx="9" cy="6" r=".8"/><circle cx="15" cy="6" r=".8"/><circle cx="9" cy="12" r=".8"/><circle cx="15" cy="12" r=".8"/><circle cx="9" cy="18" r=".8"/><circle cx="15" cy="18" r=".8"/>"#,
    ZoomIn => r#"<circle cx="11" cy="11" r="6.5"/><path d="M16 16l4.5 4.5M8 11h6M11 8v6"/>"#,
    ZoomOut => r#"<circle cx="11" cy="11" r="6.5"/><path d="M16 16l4.5 4.5M8 11h6"/>"#,
    Expand => r#"<path d="M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5"/>"#,
    ChevronRight => r#"<path d="M9 5l7 7-7 7"/>"#,
    ChevronLeft => r#"<path d="M15 5l-7 7 7 7"/>"#,
    ChevronDown => r#"<path d="M5 9l7 7 7-7"/>"#,
    ChevronUp => r#"<path d="M5 15l7-7 7 7"/>"#,
    ArrowUp => r#"<path d="M12 19.5v-15M6.5 10L12 4.5l5.5 5.5"/>"#,
    ArrowDown => r#"<path d="M12 4.5v15M6.5 14l5.5 5.5 5.5-5.5"/>"#,
    Image => r#"<path d="M3.5 4.5h17v15h-17zM3.5 16l5-5 4 4 3-3 5 5"/><circle cx="15.5" cy="8.5" r="1.5"/>"#,
    Check => r#"<path d="M4.5 12.5l5 5 10-11"/>"#,
    ListCheck => r#"<path d="M11 6h9.5M11 12h9.5M11 18h9.5M3.5 6l1.5 1.5L8 4.5M3.5 12l1.5 1.5L8 10.5M3.5 18l1.5 1.5L8 16.5"/>"#,
    Wifi => r#"<path d="M2.5 9a14 14 0 0 1 19 0M5.5 12.5a9.5 9.5 0 0 1 13 0M8.5 16a5 5 0 0 1 7 0M12 19.5h.01"/>"#,
    Satellite => r#"<path d="M4.5 8.5l11 11a7.8 7.8 0 0 1-11-11zM10 14l3-3M14 3.5a6.5 6.5 0 0 1 6.5 6.5M14 7a3 3 0 0 1 3 3"/>"#,
    Star => r#"<path d="M12 3l2.8 5.9 6.2.8-4.6 4.3 1.2 6.2L12 17.2 6.4 20.2l1.2-6.2L3 9.7l6.2-.8z"/>"#,
    Crown => r#"<path d="M3.5 8l4 4 4.5-6.5 4.5 6.5 4-4-2 10.5h-13zM5.5 20.5h13"/>"#,
    Sun => r#"<circle cx="12" cy="12" r="4"/><path d="M12 2.5v2.5M12 19v2.5M2.5 12H5M19 12h2.5M5.3 5.3l1.8 1.8M16.9 16.9l1.8 1.8M5.3 18.7l1.8-1.8M16.9 7.1l1.8-1.8"/>"#,
    Clock => r#"<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.5 2"/>"#,
    Calendar => r#"<path d="M3.5 5.5h17v15h-17zM3.5 10h17M8 3v5M16 3v5"/>"#,
    External => r#"<path d="M14 4h6v6M20 4l-9 9M18 14v6H4V6h6"/>"#,
    SignOut => r#"<path d="M9 4H4.5v16H9M15.5 7.5L20 12l-4.5 4.5M20 12H9"/>"#,
    Download => r#"<path d="M12 4v11M7.5 10.5L12 15l4.5-4.5M4.5 19.5h15"/>"#,
    Import => r#"<path d="M14 3.5H6v17h12V7.5zM14 3.5v4h4M12 10.5v6M9.5 14l2.5 2.5 2.5-2.5"/>"#,
    Paperclip => r#"<path d="M20 11.5l-7.8 7.8a5 5 0 0 1-7.1-7.1l8.5-8.5a3.3 3.3 0 0 1 4.7 4.7l-8.5 8.5a1.7 1.7 0 0 1-2.4-2.4l7.8-7.8"/>"#,
    Info => r#"<circle cx="12" cy="12" r="9"/><path d="M12 11v5.5M12 7.5h.01"/>"#,
    Warning => r#"<path d="M12 3.5l9.5 16.5h-19zM12 10v4.5M12 17.5h.01"/>"#,
    CircleCheck => r#"<circle cx="12" cy="12" r="9"/><path d="M8 12.5l3 3 5-6"/>"#,
    Ban => r#"<circle cx="12" cy="12" r="8.5"/><path d="M6 6l12 12"/>"#,
    Pause => r#"<circle cx="12" cy="12" r="8.5"/><path d="M10 9v6M14 9v6"/>"#,
    List => r#"<path d="M8.5 6h12M8.5 12h12M8.5 18h12M3.5 6h.01M3.5 12h.01M3.5 18h.01"/>"#,
    Discord => r#"<path d="M8.5 5.5a14 14 0 0 0-4 1.3C2.4 10 1.9 13.2 2.1 16.3a14 14 0 0 0 4.6 2.3l1.1-1.7M15.5 5.5a14 14 0 0 1 4 1.3c2.1 3.2 2.6 6.4 2.4 9.5a14 14 0 0 1-4.6 2.3l-1.1-1.7M6.5 16.5c3.5 1.7 7.5 1.7 11 0M7.5 7.5c3-1.2 6-1.2 9 0"/><circle cx="9" cy="12.5" r="1.3"/><circle cx="15" cy="12.5" r="1.3"/>"#,
    YouTube => r#"<rect x="2.5" y="5" width="19" height="14" rx="4"/><path d="M10 9l5.2 3-5.2 3z" fill="white"/>"#,
    Twitch => r#"<path d="M6.5 3h13.5v10l-4.5 4.5H12L8.5 21v-3.5H4V5.5zM11.5 7.5v4.5M16 7.5v4.5"/>"#,
    BiliBili => r#"<rect x="3" y="7" width="18" height="13" rx="3"/><path d="M8 3.5L11 7M16 3.5L13 7M8.5 12v2M15.5 12v2"/>"#,
    Steam => r#"<circle cx="12" cy="12" r="8.5"/><circle cx="15" cy="9.5" r="2.3"/><circle cx="9" cy="15" r="1.6"/><path d="M3.8 13.4L9 15M10.4 14.2l3-2.6"/>"#,
    Burst => r#"<path d="M12 2.5l2 5.5 5.5-2-2 5.5 5 2.5-5.5 2 2 5.5-5.5-2L12 21.5 10 16l-5.5 2 2-5.5-5-2.5 5.5-2-2-5.5 5.5 2z"/>"#,
    Gift => r#"<path d="M3.5 8.5h17v4h-17zM5 12.5V21h14v-8.5M12 8.5V21M12 8.5C10.5 4 6 4.5 7 7c.6 1.4 3 1.5 5 1.5M12 8.5c1.5-4.5 6-4 5-1.5-.6 1.4-3 1.5-5 1.5"/>"#,
    Hammer => r#"<path d="M13.5 3.5l7 7-2.5 2.5-7-7zM12.5 8.5L4 17l3 3 8.5-8.5"/>"#,
    Wrench => r#"<path d="M14.5 4a4.5 4.5 0 0 0-4.3 5.9L4 16.1 7.9 20l6.2-6.2A4.5 4.5 0 0 0 20 9.5l-2.7 2.7-3-.5-.5-3z"/>"#,
    Code => r#"<path d="M8.5 7L3.5 12l5 5M15.5 7l5 5-5 5M13.5 4.5l-3 15"/>"#,
    Box => r#"<path d="M3.5 8l8.5-4 8.5 4v8.5L12 20.5l-8.5-4zM3.5 8l8.5 4 8.5-4M12 12v8.5"/>"#,
    BoxOpen => r#"<path d="M4 10.5v6.5l8 4 8-4v-6.5M4 10.5l8 4 8-4M12 14.5V21M4 10.5L2 7l8-3.5 2 3M20 10.5L22 7l-8-3.5-2 3"/>"#,
    LayerGroup => r#"<path d="M12 3.5l9 4.5-9 4.5L3 8zM3 12l9 4.5 9-4.5M3 16l9 4.5 9-4.5"/>"#,
    Lock => r#"<path d="M6 11h12v9.5H6zM8.5 11V7.5a3.5 3.5 0 0 1 7 0V11"/>"#,
    Unlock => r#"<path d="M6 11h12v9.5H6zM8.5 11V7.5a3.5 3.5 0 0 1 6.8-1.2"/>"#,
    Branch => r#"<circle cx="7" cy="5.5" r="2"/><circle cx="7" cy="18.5" r="2"/><circle cx="17" cy="7.5" r="2"/><path d="M7 7.5v9M17 9.5c0 4-10 3-10 7"/>"#,
    Share => r#"<circle cx="17.5" cy="5.5" r="2.2"/><circle cx="6.5" cy="12" r="2.2"/><circle cx="17.5" cy="18.5" r="2.2"/><path d="M8.5 11l7-4.3M8.5 13l7 4.3"/>"#,
    Unlink => r#"<path d="M10 7.5l1.5-1.5a4 4 0 0 1 5.7 5.7L15.5 13.5M8.5 10.5L6.8 12.3a4 4 0 0 0 5.7 5.7L14 16.5M4 4l16 16"/>"#,
    Broom => r#"<path d="M19.5 3.5l-7 7M9.5 9.5l5 5-2 6.5c-3 0-7.5-3.5-8.5-8.5z"/>"#,
    Tag => r#"<path d="M3.5 12.5V4h8.5l8.5 8.5-8 8zM8 8.5h.01"/>"#,
    Bookmark => r#"<path d="M6.5 3.5h11v17L12 16l-5.5 4.5z"/>"#,
    Horse => r#"<path d="M7 21v-5.5c0-1.8 1-3 1-5 0-3.2 2.2-6.2 6-7l1.2-1.5 1 2.2c2.1.7 3.5 2.6 4 5l-2 1.5-2.7-1.2-1.5 2.5c0 2 1 3.5 1 5.5V21M15.5 7.5h.01"/>"#,
    Dragon => r#"<path d="M3 19c3-1 5-3 6-6 1.5 1 3 1 4.5.5L21 6l-6 2.5c-.5-1.5-2-2.5-3.5-2.5l1-3-3 2.5C7.5 6 6 7.5 6 10l-3 2 3 .5c-.5 2.5-1.5 4.5-3 6.5z"/>"#,
    Scroll => r#"<path d="M7 4h11a2 2 0 0 1 2 2v1h-4M7 4a2 2 0 0 0-2 2v12a2 2 0 0 1-2 2h11a2 2 0 0 0 2-2V6a2 2 0 0 1 2-2M9 9h4M9 13h4"/>"#,
    Fish => r#"<path d="M3 12c3-5 9-6 14-2l4-3v10l-4-3c-5 4-11 3-14-2zM8 11h.01"/>"#,
    Shield => r#"<path d="M12 3l8 3v6c0 4.5-3.5 7.5-8 9-4.5-1.5-8-4.5-8-9V6zM12 3v18"/>"#,
    Shirt => r#"<path d="M8 3.5L3 6.5l2 4 2-1v11h10v-11l2 1 2-4-5-3c-.5 1.5-2 2.5-4 2.5S8.5 5 8 3.5z"/>"#,
}

impl Icon {
    pub fn handle(self) -> Handle {
        static HANDLES: OnceLock<Vec<Handle>> = OnceLock::new();
        let handles = HANDLES.get_or_init(|| {
            ALL.iter()
                .map(|i| {
                    let svg = format!(
                        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{}</svg>"#,
                        body(*i)
                    );
                    Handle::from_memory(svg.into_bytes())
                })
                .collect()
        });
        handles[self as usize].clone()
    }
}

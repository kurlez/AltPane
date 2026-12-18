//! Small vector glyphs for Bluetooth classes and for the brief period before
//! native window icons arrive. App bitmaps from Windows always take priority.
use super::*;
use bluetooth::DeviceType;
use rune::{Icon, icon};

macro_rules! glyph {
    ($name:ident,$data:literal) => {
        pub static $name:Icon=Icon{name:stringify!($name),view:24.,body:concat!(
            r#"<path fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" d=""#,
            $data,r#""/>"#)};
    }
}
glyph!(RADIO, "M6 6L18 17L12 22V2L18 7L6 18");
glyph!(
    HEADPHONES,
    "M3 15V12A9 9 0 0 1 21 12V15 M3 14Q3 12 5 12H8V21H6Q3 21 3 18Z M21 14Q21 12 19 12H16V21H18Q21 21 21 18Z"
);
glyph!(
    SPEAKER,
    "M6 2H18Q20 2 20 4V20Q20 22 18 22H6Q4 22 4 20V4Q4 2 6 2Z M8 15A4 4 0 1 0 16 15A4 4 0 1 0 8 15 M11 6H13"
);
glyph!(
    KEYBOARD,
    "M4 5H20Q22 5 22 7V17Q22 19 20 19H4Q2 19 2 17V7Q2 5 4 5Z M6 9H6.1 M10 9H10.1 M14 9H14.1 M18 9H18.1 M6 12H6.1 M10 12H10.1 M14 12H14.1 M18 12H18.1 M8 15H16"
);
glyph!(MOUSE, "M5 9A7 7 0 0 1 19 9V15A7 7 0 0 1 5 15Z M12 6V10");
glyph!(
    PHONE,
    "M7 2H17Q19 2 19 4V20Q19 22 17 22H7Q5 22 5 20V4Q5 2 7 2Z M11 18H13"
);
glyph!(
    MONITOR,
    "M4 4H20Q22 4 22 6V15Q22 17 20 17H4Q2 17 2 15V6Q2 4 4 4Z M12 17V21M8 21H16"
);
glyph!(
    GAMEPAD,
    "M8 6H16Q20 6 21 11L22 17Q22 21 18 18L15 15H9L6 18Q2 21 2 17L3 11Q4 6 8 6Z M6 11H10M8 9V13M15 11H15.1M18 9H18.1"
);
glyph!(
    MIC,
    "M9 5A3 3 0 0 1 15 5V11A3 3 0 0 1 9 11Z M5 11A7 7 0 0 0 19 11M12 18V22"
);
glyph!(
    WATCH,
    "M8 5L9 2H15L16 5M8 19L9 22H15L16 19 M9 5H15Q19 5 19 9V15Q19 19 15 19H9Q5 19 5 15V9Q5 5 9 5Z M12 9V12L14 14"
);
glyph!(
    BROWSER,
    "M2 12A10 10 0 1 0 22 12A10 10 0 1 0 2 12 M2 12H22 M12 2C6 8 6 16 12 22C18 16 18 8 12 2"
);
glyph!(TERMINAL, "M4 6L10 12L4 18M12 18H20");
glyph!(CODE, "M7 7L2 12L7 17 M17 7L22 12L17 17 M14 4L10 20");
glyph!(SHEET, "M3 4H21V20H3Z M3 9H21M3 14H21M10 4V20");
glyph!(NOTE, "M5 2H15L20 7V22H5Z M9 9H14M9 13H16M9 17H13");
glyph!(
    GEAR,
    "M5 9L3 7L7 3L9 5L10 2H14L15 5L18 4L21 7L19 10L22 11V14L19 15L20 18L17 21L14 19L13 22H10L9 19L6 20L3 17L5 14L2 13V10Z M8.5 12A3.5 3.5 0 1 0 15.5 12A3.5 3.5 0 1 0 8.5 12"
);
glyph!(
    FOLDER,
    "M2 6Q2 4 4 4H9L12 7H20Q22 7 22 9V18Q22 20 20 20H4Q2 20 2 18Z M2 10H22"
);
glyph!(
    CALC,
    "M5 2H19V22H5Z M8 6H16 M9 11H9.1 M15 11H15.1 M9 16H9.1 M15 16H15.1"
);
// Local vector fallbacks only. Never fetch logos or send process names online.
static OPENAI: Icon = Icon::svg("app-openai", include_str!("../../assets/icons/openai.svg"));
static FEISHU: Icon = Icon::svg("app-feishu", include_str!("../../assets/icons/feishu.svg"));
static FEISHU_HEAD: Icon = Icon::svg(
    "app-feishu-head",
    include_str!("../../assets/icons/feishu-head.svg"),
);
static FEISHU_WING: Icon = Icon::svg(
    "app-feishu-wing",
    include_str!("../../assets/icons/feishu-wing.svg"),
);
static CLAUDE: Icon = Icon::svg(
    "app-claude",
    include_str!("../../assets/icons/claude-color.svg"),
);
static DEEPSEEK: Icon = Icon::svg(
    "app-deepseek",
    include_str!("../../assets/icons/deepseek-color.svg"),
);

fn brand(name: &str) -> Option<&'static Icon> {
    match name {
        "chatgpt" | "chatgpt desktop" | "openai.chatgpt" | "chatgpt.exe" | "chatgptdesktop" => {
            Some(&OPENAI)
        }
        "飞书" | "feishu" | "feishu.exe" | "lark" | "lark.exe" | "larksuite" | "lark desktop"
        | "飞书会议" => Some(&FEISHU),
        "claude" | "claude desktop" => Some(&CLAUDE),
        "deepseek" | "深度求索" => Some(&DEEPSEEK),
        _ => None,
    }
}

pub fn window(e: &Entry, size: f32) -> El {
    // Only consider the caption for a generic host; a browser tab titled
    // ChatGPT or a document named 飞书 must still have its host's icon.
    if (e.process.eq_ignore_ascii_case("ApplicationFrameHost") || e.process.starts_with("PID "))
        && let Some(shape) = brand(&e.title.trim().to_ascii_lowercase())
    {
        return brand_tile(shape, size);
    }
    app(&e.process, size)
}

fn brand_tile(shape: &'static Icon, size: f32) -> El {
    let plate = el()
        .size(size, size)
        .radius(size * 0.23)
        .center()
        .fill(Color::WHITE);
    // The small native Rune build uses a single ink per glyph. Overlay
    // Feishu's three paths in their shared viewBox to preserve the colours.
    if shape.name == FEISHU.name {
        let edge = size * 0.95;
        let offset = (size - edge) / 2.;
        let layer = |glyph: &'static Icon, tint| {
            icon(glyph, edge)
                .pin(Some(offset), Some(offset), None, None)
                .color(Color::srgb(tint))
        };
        return plate
            .child(layer(&FEISHU, 0x00C5DB))
            .child(layer(&FEISHU_HEAD, 0x00BC99))
            .child(layer(&FEISHU_WING, 0x3370FF));
    }
    let tint = match shape.name {
        "app-claude" => 0xd97757,
        "app-deepseek" => 0x4d6bfe,
        _ => 0x151515,
    };
    plate.child(icon(shape, size * 0.78).color(Color::srgb(tint)))
}

pub fn device(kind: DeviceType, size: f32, color: Color) -> El {
    use DeviceType::*;
    let shape = match kind {
        Headphones => &HEADPHONES,
        Speaker => &SPEAKER,
        Keyboard => &KEYBOARD,
        Mouse => &MOUSE,
        Phone => &PHONE,
        Computer => &MONITOR,
        Gamepad => &GAMEPAD,
        Microphone => &MIC,
        Watch => &WATCH,
        Other => &RADIO,
    };
    icon(shape, size).color(color)
}

pub fn app(name: &str, size: f32) -> El {
    let lower = name.trim().to_ascii_lowercase();
    if let Some(shape) = brand(&lower) {
        return brand_tile(shape, size);
    }
    let (shape, color) = match lower.as_str() {
        "explorer" => (&FOLDER, 0xd4952e),
        "code" | "visual studio code" => (&CODE, 0x217bc9),
        "msedge" | "chrome" | "firefox" => (&BROWSER, 0x15818f),
        "windowsterminal" | "cmd" | "powershell" => (&TERMINAL, 0x454f67),
        "notepad" | "记事本" => (&NOTE, 0x3386ab),
        "excel" => (&SHEET, 0x168060),
        "systemsettings" => (&GEAR, 0x536985),
        "计算器" | "calc" => (&CALC, 0x4571a4),
        _ => return initial(name, size),
    };
    el().size(size, size)
        .radius(size * 0.23)
        .center()
        .fill(Color::srgb(color))
        .child(icon(shape, size * 0.7).color(Color::WHITE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_brand_marks_cover_packaged_and_localized_names() {
        for (name, glyph) in [
            ("ChatGPT", &OPENAI),
            ("OpenAI.ChatGPT", &OPENAI),
            ("Feishu", &FEISHU),
            ("飞书", &FEISHU),
            ("Lark", &FEISHU),
        ] {
            assert_eq!(brand(&name.to_ascii_lowercase()).unwrap().name, glyph.name);
            assert_eq!(glyph.view_box(), Some([0., 0., 24., 24.]));
        }
        assert!(brand("chatgpt.txt").is_none());
        assert!(brand("飞书 - microsoft edge").is_none());
    }
}

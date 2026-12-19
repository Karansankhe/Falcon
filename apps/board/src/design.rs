//! The alineo control-plane design system, ported from the dashboard's web app
//! (`ui/web/src/styles.css` and `lib.tsx` on `ui-final-google`): Inter and Geist Mono, warm
//! oat neutrals, the maroon brand colour, light mode only, 6/8/12 px radii, and tone badges.

use rune::tok::TextStyle;
use rune::{Color, El, el, row, text};

fn rgb(hex: u32) -> Color {
    Color::srgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

// --- colours (styles.css @theme) -------------------------------------------------------------
pub fn background() -> Color {
    rgb(0xf5ede2)
}
pub fn foreground() -> Color {
    rgb(0x3a2e28)
}
pub fn muted() -> Color {
    rgb(0xece0cf)
}
pub fn muted_foreground() -> Color {
    rgb(0x8b7a6c)
}
pub fn card_bg() -> Color {
    rgb(0xfbf6ee)
}
pub fn border() -> Color {
    rgb(0xe3d5c2)
}
pub fn input_border() -> Color {
    rgb(0xd5c4ac)
}
pub fn primary() -> Color {
    rgb(0x7a1b48)
}
pub fn primary_hover() -> Color {
    rgb(0x651539)
}
pub fn primary_soft() -> Color {
    rgb(0xf1dde4)
}

// --- radii -------------------------------------------------------------------------------------
pub const R_CHROME: f32 = 6.0;
pub const R_INPUT: f32 = 8.0;
pub const R_CARD: f32 = 12.0;
pub const R_PILL: f32 = 999.0;

// --- type (rem = 16 px) ------------------------------------------------------------------------
pub const PAGE: TextStyle = TextStyle::new(24.0, 600.0).tracking(-0.6);
pub const SECTION: TextStyle = TextStyle::new(15.0, 600.0).tracking(-0.2);
pub const BODY: TextStyle = TextStyle::new(14.0, 400.0);
pub const BODY_MEDIUM: TextStyle = TextStyle::new(14.0, 500.0);
pub const SMALL: TextStyle = TextStyle::new(13.0, 400.0);
pub const SMALL_MEDIUM: TextStyle = TextStyle::new(13.0, 500.0);
pub const XS: TextStyle = TextStyle::new(12.0, 400.0);
pub const BADGE: TextStyle = TextStyle::new(11.0, 500.0);
pub const LOGO: TextStyle = TextStyle::new(17.0, 600.0).tracking(-0.34);

// --- tones (lib.tsx TONES) ---------------------------------------------------------------------
#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Ok,
    Warn,
    Bad,
    Info,
    Neutral,
    Brand,
}

/// The three colours of a tone, as the Tailwind classes in `lib.tsx` give them.
#[derive(Clone, Copy, Debug)]
pub struct ToneColors {
    pub text: Color,
    pub background: Color,
    pub border: Color,
}

impl Tone {
    /// This tone's text, soft background and border colours.
    pub fn colors(self) -> ToneColors {
        let (text, background, border) = match self {
            Tone::Ok => (rgb(0x059669), rgb(0xecfdf5), rgb(0xa7f3d0)),
            Tone::Warn => (rgb(0xd97706), rgb(0xfffbeb), rgb(0xfde68a)),
            Tone::Bad => (rgb(0xe11d48), rgb(0xfff1f2), rgb(0xfecdd3)),
            Tone::Info => (rgb(0x0284c7), rgb(0xf0f9ff), rgb(0xbae6fd)),
            Tone::Neutral => (muted_foreground(), muted(), self::border()),
            Tone::Brand => (primary(), primary_soft(), primary().alpha(0.2)),
        };
        ToneColors {
            text,
            background,
            border,
        }
    }
}

/// Agent and run states to a tone, as `statusTone` and `nodeTone` do in the dashboard.
pub fn state_tone(state: &str) -> Tone {
    match state {
        "running" | "working" => Tone::Ok,
        "provisioning" | "spawning" | "starting" | "open" => Tone::Info,
        "paused" | "blocked" | "pending" => Tone::Warn,
        "failed" | "lost" | "aborted" | "denied" => Tone::Bad,
        "completed" | "allowed" => Tone::Ok,
        "done" | "closed" => Tone::Neutral,
        _ => Tone::Neutral,
    }
}

/// `<Badge>`: a pill with a 1 px border, 11 px medium text.
pub fn badge(label: impl Into<String>, tone: Tone) -> El {
    let colors = tone.colors();
    row()
        .h(20.0)
        .px(8.0)
        .center_y()
        .gap(4.0)
        .radius(R_PILL)
        .fill(colors.background)
        .border(1.0, colors.border)
        .child(text(label.into()).font(BADGE).color(colors.text))
}

/// `<StatusBadge>`: a badge with a dot in its own colour.
pub fn status_badge(state: &str) -> El {
    let colors = state_tone(state).colors();
    row()
        .h(20.0)
        .px(8.0)
        .center_y()
        .gap(5.0)
        .radius(R_PILL)
        .fill(colors.background)
        .border(1.0, colors.border)
        .child(el().size(6.0, 6.0).radius(3.0).fill(colors.text))
        .child(text(state_label(state)).font(BADGE).color(colors.text))
}

/// alineod's state names, in the words a person uses.
pub fn state_label(state: &str) -> String {
    match state {
        "running" => "working",
        "done" => "idle",
        "provisioning" => "starting",
        "aborted" => "ended",
        "open" => "active",
        "closed" => "ended",
        s => s,
    }
    .to_owned()
}

/// `<Card>`: 12 px corners, zinc border, near-white fill.
pub fn card() -> El {
    rune::col()
        .radius(R_CARD)
        .fill(card_bg())
        .border(1.0, border())
        .clip_rounded(R_CARD)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    /// `data-variant="solid"`: the brand colour.
    Solid,
    /// The ui-sdk default: white with a zinc border.
    Outline,
}

/// `<Button>` at the dashboard's `btn-sm` size.
pub fn button(key: String, label: &str, variant: Variant) -> El {
    let (fill, text_color, border_color, hover) = match variant {
        Variant::Solid => (primary(), rgb(0xffffff), primary(), primary_hover()),
        Variant::Outline => (background(), foreground(), border(), muted()),
    };
    el().key(key)
        .h(30.0)
        .px(12.0)
        .center()
        .radius(R_CHROME)
        .fill(fill)
        .border(1.0, border_color)
        .hover_fill(hover)
        .child(text(label.to_owned()).font(SMALL_MEDIUM).color(text_color))
}

/// A `size-2` status dot.
pub fn dot(color: Color) -> El {
    el().size(8.0, 8.0).radius(4.0).fill(color)
}

/// A one-pixel rule along the bottom of a header row.
pub fn bottom_rule(element: El) -> El {
    element.border_sides([0.0, 0.0, 1.0, 0.0], border())
}

/// The canvas paper: the page colour, a little deeper, so the dotted swarm view reads as a sheet.
pub fn paper() -> Color {
    rgb(0xf3e9db)
}

/// The dots printed on the canvas paper.
pub fn paper_dot() -> Color {
    rgb(0xe2d3bd)
}

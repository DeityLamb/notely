//! Colours, fonts and text styles.

use notely_core::highlight::{Token, highlight};
use notely_core::{Attrs, Block, COLORS, Kind, mark};
use rune::tok::TextStyle;
use rune::{Color, Span};

/// Width of one indent level and of the list marker gutter.
pub const STEP: f32 = 26.0;
pub const BODY: f32 = 16.0;

/// Inter, for text. Its bold and italic are faces of their own.
pub const FONTS: &[&[u8]] = &[
    include_bytes!("../fonts/Inter-Regular.ttf"),
    include_bytes!("../fonts/Inter-Bold.ttf"),
    include_bytes!("../fonts/Inter-Italic.ttf"),
    include_bytes!("../fonts/Inter-BoldItalic.ttf"),
];
pub const FAMILIES: (&str, &str) = ("Inter", "IBM Plex Mono");

/// Seconds anything takes to fade in or out: handles, buttons, popups.
pub const FADE: f32 = 0.15;
/// Seconds a page takes to slide in, and out.
pub const SLIDE: (f32, f32) = (0.16, 0.12);
/// Seconds it takes to move to another place in the window.
pub const MOVE: f32 = 0.22;

/// Size of a page's title.
pub const TITLE: f32 = 40.0;

/// The covers a page can have, by the name they are saved under: the
/// colour of their top left corner and of their bottom right one.
pub const COVERS: [(&str, u32, u32); 12] = [
    ("red", 0xe0_6c_5f, 0xe0_6c_5f),
    ("yellow", 0xf2_c4_5a, 0xf2_c4_5a),
    ("green", 0x6f_b3_8a, 0x6f_b3_8a),
    ("blue", 0x5b_8f_d9, 0x5b_8f_d9),
    ("purple", 0x9a_7a_d1, 0x9a_7a_d1),
    ("gray", 0x9b_9a_97, 0x9b_9a_97),
    ("sunset", 0xff_9a_8b, 0xff_6a_88),
    ("peach", 0xff_ec_d2, 0xfc_b6_9f),
    ("mint", 0xd4_fc_79, 0x96_e6_a1),
    ("lavender", 0xe0_c3_fc, 0x8e_c5_fc),
    ("ocean", 0x2e_31_92, 0x1b_ff_ff),
    ("dusk", 0x4b_6c_b7, 0x18_28_48),
];

fn hex(rgb: u32) -> Color {
    Color::srgb(rgb)
}

/// The corner colours of a cover; a cover this version does not know is grey.
pub fn cover(name: &str) -> (Color, Color) {
    let grey = COVERS[5];
    let (_, a, b) = COVERS.iter().find(|(n, ..)| *n == name).unwrap_or(&grey);
    (hex(*a), hex(*b))
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color,
    pub fg: Color,
    pub muted: Color,
    pub faint: Color,
    pub line: Color,
    /// Background of code blocks and of inline code.
    pub code_bg: Color,
    pub code_fg: Color,
    pub accent: Color,
    pub select: Color,
    /// Laid over blocks that are selected as blocks.
    pub picked: Color,
    /// Colours of code: comments, strings, numbers, keywords, types and
    /// called names.
    pub syntax: [Color; 6],
    /// The colours of `notely_core::COLORS`, for text and for the
    /// background behind it. The first, the default, is `fg` and no
    /// background.
    pub text: [Color; COLORS.len()],
    pub back: [Color; COLORS.len()],
}

impl Palette {
    pub fn new(dark: bool) -> Self {
        if dark {
            Palette {
                dark,
                bg: hex(0x19_19_19),
                fg: hex(0xe3_e2_de),
                muted: hex(0x8a_88_82),
                faint: hex(0x5c_5a_55),
                line: hex(0x2e_2e_2c),
                code_bg: hex(0x26_26_26),
                code_fg: hex(0xcf_51_48),
                accent: hex(0x5a_9c_f0),
                select: Color::srgba(0x23_83_e2_33),
                // Gives #1a2735 on the background.
                picked: Color::srgba(0x23_83_e2_23),
                syntax: [
                    hex(0x7a_7e_85),
                    hex(0x6a_ab_73),
                    hex(0x2a_ac_b8),
                    hex(0xcf_8e_6d),
                    hex(0xc7_7d_bb),
                    hex(0x56_a8_f5),
                ],
                text: [
                    hex(0xe3_e2_de),
                    hex(0x9b_9b_9b),
                    hex(0xba_85_6f),
                    hex(0xc7_7d_48),
                    hex(0xca_98_49),
                    hex(0x52_9e_72),
                    hex(0x5e_87_c9),
                    hex(0x9d_68_d3),
                    hex(0xd1_57_96),
                    hex(0xdf_54_52),
                ],
                back: [
                    Color::TRANSPARENT,
                    hex(0x2f_2f_2f),
                    hex(0x4a_32_28),
                    hex(0x5c_3b_23),
                    hex(0x56_43_28),
                    hex(0x24_3d_30),
                    hex(0x14_3a_4e),
                    hex(0x3c_2d_49),
                    hex(0x4e_2c_3c),
                    hex(0x52_2e_2a),
                ],
            }
        } else {
            Palette {
                dark,
                bg: hex(0xff_ff_ff),
                fg: hex(0x2b_2a_27),
                muted: hex(0x8f_8d_86),
                faint: hex(0xb9_b7_b0),
                line: hex(0xe7_e5_df),
                code_bg: hex(0xf2_f1_ee),
                code_fg: hex(0xcf_51_48),
                accent: hex(0x2f_7d_e1),
                select: Color::srgba(0x23_83_e2_33),
                picked: Color::srgba(0x23_83_e2_23),
                syntax: [
                    hex(0x8c_8c_8c),
                    hex(0x06_7d_17),
                    hex(0x17_50_eb),
                    hex(0x00_33_b3),
                    hex(0x87_10_94),
                    hex(0x00_62_7a),
                ],
                text: [
                    hex(0x2b_2a_27),
                    hex(0x78_77_74),
                    hex(0x9f_6b_53),
                    hex(0xd9_73_0d),
                    hex(0xcb_91_2f),
                    hex(0x44_83_61),
                    hex(0x33_7e_a9),
                    hex(0x90_65_b0),
                    hex(0xc1_4c_8a),
                    hex(0xd4_4c_47),
                ],
                back: [
                    Color::TRANSPARENT,
                    hex(0xf1_f1_ef),
                    hex(0xf4_ee_ee),
                    hex(0xfb_ec_dd),
                    hex(0xfb_f3_db),
                    hex(0xed_f3_ec),
                    hex(0xe7_f3_f8),
                    hex(0xf6_f3_f9),
                    hex(0xfa_f1_f5),
                    hex(0xfd_eb_ec),
                ],
            }
        }
    }

    /// The colours on the sidebar, which is the same blue in the light and in
    /// the dark. It takes dark text: white is too faint on it to read.
    pub fn sidebar(&self) -> Self {
        let ink = hex(0x0f_14_17);
        Palette {
            bg: hex(0x25_96_be),
            line: hex(0x4f_b1_d4),
            fg: ink,
            muted: hex(0x14_22_29),
            faint: hex(0x14_22_29),
            accent: ink,
            select: Color::srgba(0xff_ff_ff_66),
            ..*self
        }
    }
}

/// Text of the app itself: menus, buttons, popups.
pub fn label(size: f32) -> TextStyle {
    TextStyle::new(size, 400.0).lh((size * 1.4).round())
}

pub fn title() -> TextStyle {
    TextStyle::new(TITLE, 700.0).lh(48.0)
}

/// Blocks whose text is source, set in the monospace face: code, and the
/// TeX of a formula.
pub fn is_source(kind: Kind) -> bool {
    matches!(kind, Kind::Code | Kind::Math)
}

/// The style of a block's text, before the formatting of its parts.
pub fn style(kind: Kind) -> TextStyle {
    match kind {
        Kind::H1 => TextStyle::new(30.0, 700.0).lh(38.0),
        Kind::H2 => TextStyle::new(24.0, 700.0).lh(32.0),
        Kind::H3 => TextStyle::new(20.0, 700.0).lh(28.0),
        Kind::Code | Kind::Math => TextStyle::new(13.5, 400.0).lh(21.5).mono(),
        Kind::Page(_) => TextStyle::new(BODY, 700.0).lh(25.5),
        _ => TextStyle::new(BODY, 400.0).lh(25.5),
    }
}

/// Colour of a run of a block's text: a colour given to it wins over that
/// of inline code and links, but done to-dos are muted all the same.
pub fn color(b: &Block, attrs: &Attrs, pal: &Palette) -> Color {
    let done = b.kind == Kind::Todo && b.checked;
    if attrs.color != 0 && !done {
        pal.text[usize::from(attrs.color)]
    } else if attrs.marks & mark::CODE != 0 && !is_source(b.kind) {
        pal.code_fg
    } else if done || attrs.link.is_some() {
        pal.muted
    } else {
        pal.fg
    }
}

/// The formatting of a block's text: one span per run, or per piece of
/// syntax in a code block. Without `ink` nothing of it shows, but it takes
/// the same space.
pub fn spans(b: &Block, pal: &Palette, ink: bool) -> Vec<Span> {
    let text = b.text.as_str();
    let mut at = 0;
    if b.kind == Kind::Code {
        if !ink {
            return Vec::new();
        }
        let pieces = highlight(text, b.lang).into_iter();
        return pieces
            .map(|(len, token)| {
                at += len;
                let color = match token {
                    Token::Plain => pal.fg,
                    Token::Comment => pal.syntax[0],
                    Token::String => pal.syntax[1],
                    Token::Number => pal.syntax[2],
                    Token::Keyword => pal.syntax[3],
                    Token::Type => pal.syntax[4],
                    Token::Function => pal.syntax[5],
                };
                Span::new(at - len, at).color(color)
            })
            .collect();
    }
    let size = style(b.kind).size;
    b.text
        .runs()
        .map(|(s, attrs)| {
            at += s.len();
            let has = |m: u8| attrs.marks & m != 0;
            let mut span = Span::new(at - s.len(), at);
            if has(mark::BOLD) {
                span = span.weight(700.0);
            }
            if has(mark::ITALIC) {
                span = span.italic();
            }
            if has(mark::CODE) {
                span = span.mono().size(size * 0.86);
            }
            if ink {
                let color = color(b, attrs, pal);
                span = span.color(color);
                if has(mark::UNDERLINE) || attrs.link.is_some() {
                    span = span.underline(color);
                }
                // Inline code reads as code by its wider, rounded plate.
                match (attrs.bg, has(mark::CODE)) {
                    (0, true) => span = span.bg(pal.code_bg, 2.5),
                    (0, false) => {}
                    (bg, code) => span = span.bg(pal.back[usize::from(bg)], if code { 2.5 } else { 0.0 }),
                }
            }
            span
        })
        .collect()
}

/// Lines through a block's text: struck text, and all of a done to-do.
pub fn strikes(b: &Block, pal: &Palette) -> Vec<(usize, usize, Option<Color>)> {
    if b.kind == Kind::Todo && b.checked {
        return vec![(0, b.text.len(), Some(pal.muted))];
    }
    let mut at = 0;
    let runs = b.text.runs().map(|(s, attrs)| {
        at += s.len();
        (at - s.len(), at, attrs)
    });
    runs.filter(|(.., attrs)| attrs.marks & mark::STRIKE != 0 && b.kind.is_rich())
        .map(|(from, to, attrs)| (from, to, Some(color(b, attrs, pal))))
        .collect()
}

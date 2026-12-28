//! Formulas: TeX typeset by RaTeX, a Rust port of KaTeX's layout, and drawn
//! from the outlines of the KaTeX fonts it lays them out for.
//!
//! `math/katex.br` holds the fonts (`tools/katex.py` builds it); they are
//! unpacked the first time a formula is drawn. A formula is laid out once
//! and rendered at the exact pixel size and colour it is drawn at, so it is
//! sharp at any size and on any screen.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Read;
use std::rc::Rc;
use std::sync::OnceLock;

use ratex_font::FontId;
use ratex_layout::{LayoutOptions, layout, to_display_list};
use ratex_types::display_item::{DisplayItem, DisplayList};
use ratex_types::path_command::PathCommand;
use rune::Pixels;
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};

const FONTS: &[u8] = include_bytes!("../math/katex.br");
/// Layouts and images kept.
const KEEP: usize = 256;
/// Room around a formula's box for ink that reaches past it (the tail of an
/// italic f, a tall integral), in font sizes.
const BLEED: f32 = 0.2;
/// Longest side of a rendered formula, in pixels.
const MAX_SIDE: f32 = 4096.0;

/// A formula laid out, in font sizes.
pub type Layout = Result<Rc<DisplayList>, String>;

/// A rendered formula, and the points of room left around its box.
#[derive(Clone)]
pub struct Rendered {
    pub pixels: Pixels,
    pub size: (f32, f32),
    pub pad: f32,
}

/// Formulas laid out by their TeX, and rendered by that, their size, the
/// scale of the screen and their colour. Each is emptied when it grows full:
/// what is still shown comes back at once.
#[derive(Default)]
struct Cache {
    lists: HashMap<String, Layout>,
    images: HashMap<(String, u32, u32, u32), Rendered>,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::default();
}

fn list(tex: &str) -> Layout {
    CACHE.with_borrow_mut(|cache| {
        if let Some(list) = cache.lists.get(tex) {
            return list.clone();
        }
        if cache.lists.len() >= KEEP {
            cache.lists.clear();
        }
        let list = typeset(tex);
        cache.lists.insert(tex.to_owned(), list.clone());
        list
    })
}

/// The width and height of a formula drawn at `size`, in points, or why its
/// TeX could not be read.
pub fn measure(tex: &str, size: f32) -> Result<(f32, f32), String> {
    let list = list(tex)?;
    Ok((list.width as f32 * size, (list.height + list.depth) as f32 * size))
}

/// A formula drawn at `size` points on a screen of `scale` pixels a point.
/// The formula's own colour, black, is drawn in `color` (`0xRRGGBB`), the
/// text colour of the theme; colours it sets with `\color` stay.
pub fn image(tex: &str, size: f32, scale: f32, color: u32) -> Option<Rendered> {
    let list = list(tex).ok()?;
    let key = (tex.to_owned(), size.to_bits(), scale.to_bits(), color);
    CACHE.with_borrow_mut(|cache| {
        if let Some(image) = cache.images.get(&key) {
            return Some(image.clone());
        }
        if cache.images.len() >= KEEP {
            cache.images.clear();
        }
        let (pixmap, pad) = render(&list, size * scale, color)?;
        let (w, h) = (pixmap.width(), pixmap.height());
        let rgba = pixmap.pixels().iter().flat_map(|p| {
            let p = p.demultiply();
            [p.red(), p.green(), p.blue(), p.alpha()]
        });
        let pixels = Pixels::from_rgba(w, h, rgba.collect());
        let image = Rendered { pixels, size: (w as f32 / scale, h as f32 / scale), pad: pad / scale };
        cache.images.insert(key, image.clone());
        Some(image)
    })
}

/// Lays a formula out in display style, in font sizes with y downward and
/// the baseline at `height`.
fn typeset(tex: &str) -> Layout {
    let ast = ratex_parser::parse(tex).map_err(|e| e.message)?;
    let list = to_display_list(&layout(&ast, &LayoutOptions::default()));
    Ok(Rc::new(list))
}

/// The KaTeX fonts, by the name RaTeX gives them.
fn fonts() -> &'static HashMap<FontId, ttf_parser::Face<'static>> {
    static FACES: OnceLock<HashMap<FontId, ttf_parser::Face<'static>>> = OnceLock::new();
    FACES.get_or_init(|| {
        let mut data = Vec::new();
        if brotli_decompressor::Decompressor::new(FONTS, 1 << 16).read_to_end(&mut data).is_err() {
            return HashMap::new();
        }
        let data: &'static [u8] = data.leak();
        let Some(end) = data.iter().position(|&b| b == b'\n') else { return HashMap::new() };
        let mut at = end + 1;
        let mut faces = HashMap::new();
        for entry in std::str::from_utf8(&data[..end]).unwrap_or_default().split(' ') {
            let Some((name, len)) = entry.split_once(':') else { continue };
            let Ok(len) = len.parse::<usize>() else { break };
            let font = data.get(at..at + len).and_then(|bytes| ttf_parser::Face::parse(bytes, 0).ok());
            if let (Some(id), Some(font)) = (FontId::parse(name), font) {
                faces.insert(id, font);
            }
            at += len;
        }
        faces
    })
}

/// Renders a laid out formula at `em` pixels per font size, with room
/// around it; returns the image and the pixels of room on each side.
fn render(list: &DisplayList, em: f32, color: u32) -> Option<(Pixmap, f32)> {
    let width = list.width as f32 * em;
    let height = (list.height + list.depth) as f32 * em;
    let em = em * (MAX_SIDE / (width.max(height) + 2.0 * BLEED * em)).min(1.0);
    let pad = (BLEED * em).ceil();
    let size = |extent: f64| ((extent as f32 * em).ceil() + 2.0 * pad).max(1.0) as u32;
    let mut pixmap = Pixmap::new(size(list.width), size(list.height + list.depth))?;
    let at = |x: f64, y: f64| (pad + x as f32 * em, pad + y as f32 * em);
    let paint = |c: &ratex_types::color::Color| {
        let mut paint = Paint::default();
        if *c == ratex_types::color::Color::BLACK {
            let [_, r, g, b] = color.to_be_bytes();
            paint.set_color_rgba8(r, g, b, 255);
        } else if let Some(c) = tiny_skia::Color::from_rgba(c.r, c.g, c.b, c.a) {
            paint.set_color(c);
        }
        paint
    };
    let fonts = fonts();
    for item in &list.items {
        match item {
            DisplayItem::GlyphPath { x, y, scale, font, char_code, color } => {
                let id = FontId::parse(font).unwrap_or(FontId::MainRegular);
                let Some(face) = fonts.get(&id).or_else(|| fonts.get(&FontId::MainRegular)) else { continue };
                let ch = ratex_font::katex_ttf_glyph_char(id, *char_code);
                let Some(glyph) = face.glyph_index(ch) else { continue };
                let (x, y) = at(*x, *y);
                let scale = *scale as f32 * em / f32::from(face.units_per_em());
                let mut outline = Outline { path: PathBuilder::new(), x, y, scale };
                if face.outline_glyph(glyph, &mut outline).is_some()
                    && let Some(path) = outline.path.finish()
                {
                    pixmap.fill_path(&path, &paint(color), FillRule::Winding, Transform::identity(), None);
                }
            }
            DisplayItem::Line { x, y, width, thickness, color, dashed } => {
                let (x, y) = at(*x, *y);
                let (width, thickness) = (*width as f32 * em, (*thickness as f32 * em).max(1.0));
                // Dashes as long as four rules are thick, with gaps as long.
                let dash = if *dashed { (4.0 * thickness).max(2.0) } else { width };
                let mut from = x;
                while from < x + width {
                    let rect =
                        tiny_skia::Rect::from_xywh(from, y - thickness / 2.0, dash.min(x + width - from), thickness);
                    if let Some(rect) = rect {
                        pixmap.fill_path(
                            &PathBuilder::from_rect(rect),
                            &paint(color),
                            FillRule::Winding,
                            Transform::identity(),
                            None,
                        );
                    }
                    from += 2.0 * dash;
                }
            }
            DisplayItem::Rect { x, y, width, height, color } => {
                let (x, y) = at(*x, *y);
                if let Some(rect) = tiny_skia::Rect::from_xywh(x, y, *width as f32 * em, *height as f32 * em) {
                    pixmap.fill_path(
                        &PathBuilder::from_rect(rect),
                        &paint(color),
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
            }
            DisplayItem::Path { x, y, commands, fill, color } => {
                let (x, y) = at(*x, *y);
                if !*fill {
                    let stroke = tiny_skia::Stroke { width: 0.04 * em, ..Default::default() };
                    if let Some(path) = path(commands, x, y, em) {
                        pixmap.stroke_path(&path, &paint(color), &stroke, Transform::identity(), None);
                    }
                    continue;
                }
                // Each piece on its own and even-odd: the pieces of a
                // stretched arrow can wind either way, and a tall delimiter
                // draws its stem over its outline.
                let mut start = 0;
                for end in (1..=commands.len())
                    .filter(|&i| i == commands.len() || matches!(commands[i], PathCommand::MoveTo { .. }))
                {
                    if let Some(path) = path(&commands[start..end], x, y, em) {
                        pixmap.fill_path(&path, &paint(color), FillRule::EvenOdd, Transform::identity(), None);
                    }
                    start = end;
                }
            }
        }
    }
    Some((pixmap, pad))
}

fn path(commands: &[PathCommand], x: f32, y: f32, em: f32) -> Option<tiny_skia::Path> {
    let at = |px: f64, py: f64| (x + px as f32 * em, y + py as f32 * em);
    let mut path = PathBuilder::new();
    for c in commands {
        match *c {
            PathCommand::MoveTo { x, y } => {
                let (x, y) = at(x, y);
                path.move_to(x, y);
            }
            PathCommand::LineTo { x, y } => {
                let (x, y) = at(x, y);
                path.line_to(x, y);
            }
            PathCommand::QuadTo { x1, y1, x, y } => {
                let ((x1, y1), (x, y)) = (at(x1, y1), at(x, y));
                path.quad_to(x1, y1, x, y);
            }
            PathCommand::CubicTo { x1, y1, x2, y2, x, y } => {
                let ((x1, y1), (x2, y2), (x, y)) = (at(x1, y1), at(x2, y2), at(x, y));
                path.cubic_to(x1, y1, x2, y2, x, y);
            }
            PathCommand::Close => path.close(),
        }
    }
    path.finish()
}

/// A glyph's outline, placed with its origin at `x`, `y` and scaled from
/// font units to pixels; font units go up, pixels down.
struct Outline {
    path: PathBuilder,
    x: f32,
    y: f32,
    scale: f32,
}

impl Outline {
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x * self.scale, self.y - y * self.scale)
    }
}

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.path.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.path.line_to(x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let ((x1, y1), (x, y)) = (self.at(x1, y1), self.at(x, y));
        self.path.quad_to(x1, y1, x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let ((x1, y1), (x2, y2), (x, y)) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        self.path.cubic_to(x1, y1, x2, y2, x, y);
    }

    fn close(&mut self) {
        self.path.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_font_loads() {
        assert_eq!(fonts().len(), 19);
    }

    #[test]
    fn formulas_render() {
        let list = typeset(r"x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}").expect("typesets");
        assert!(list.height > 1.0 && list.depth > 0.5, "a display fraction is tall");
        let (image, pad) = render(&list, 20.0, 0).expect("renders");
        assert_eq!(image.height() as f32, ((list.height + list.depth) as f32 * 20.0).ceil() + 2.0 * pad);
        assert!(image.pixels().iter().filter(|p| p.alpha() > 0).count() > 200);
        assert!(typeset(r"\frac{1}{").is_err());
        assert!(typeset(r"\nosuchcommand").is_err());
    }
}

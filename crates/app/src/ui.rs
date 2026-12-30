//! Pieces the app's popups and bars are made of.

use rune::{Cursor, Curve, Easing, Edge, El, Icon, OverscrollBehavior, ScrollSpec, Transition, Tx, col, el, icon};

use crate::theme::{FADE, Palette, SLIDE};
use crate::window::Window;

/// Side of a toolbar button.
pub const TOOL: f32 = 28.0;

/// A button of a toolbar: its name and shortcut, as its tooltip gives them,
/// and its icon.
pub struct Tool {
    name: &'static str,
    keys: &'static [&'static str],
    icon: &'static Icon,
}

impl Tool {
    pub const fn new(name: &'static str, keys: &'static [&'static str], icon: &'static Icon) -> Tool {
        Tool { name, keys, icon }
    }
}

pub trait Fade {
    /// Fades in and out as it comes and goes.
    fn fade(self) -> Self;
}

impl Fade for El {
    fn fade(self) -> El {
        let curve = Curve::tween(FADE, Easing::EASE_OUT);
        self.transition(Transition::opacity()).transition_motion(curve, curve)
    }
}

pub trait Slide {
    /// Slides in from an edge, and out over it.
    fn slide(self, from: Edge) -> Self;
}

impl Slide for El {
    fn slide(self, from: Edge) -> El {
        // Nearly there at once, then settling; and out ever faster.
        let enter = Curve::tween(SLIDE.0, Easing::ENTER);
        let exit = Curve::tween(SLIDE.1, Easing::EXIT);
        // Whole until it is out of sight.
        self.transition(Transition::move_edge(from).fade_last(0.01)).transition_motion(enter, exit)
    }
}

pub trait Scroll {
    /// Scrolls up and down what does not fit, and stops dead at the ends:
    /// neither does it bounce, nor what is behind it scroll instead.
    fn scrolls(self) -> Self;
}

impl Scroll for El {
    fn scrolls(self) -> El {
        self.scroll(ScrollSpec::default()).overscroll_behavior(OverscrollBehavior::None)
    }
}

/// A square button with an icon, tinted while `on`.
pub fn tool(tool: &Tool, on: bool, pal: &Palette, press: impl Fn(&mut Window, &mut Tx) + 'static) -> El {
    button(tool.name, tool.name, pal, press)
        .size(TOOL, TOOL)
        .fill(pal.accent.alpha(if on { 0.16 } else { 0.0 }))
        .checked(on)
        .help_keys(tool.keys.iter().map(|&key| if key == "Ctrl" { command_key() } else { key }))
        .child(icon(tool.icon, 17.0).color(if on { pal.accent } else { pal.fg }))
}

fn command_key() -> &'static str {
    if rune::KeyPlatform::current().mac() { "⌘" } else { "Ctrl" }
}

/// The name of a shortcut with Ctrl, or on a Mac with Cmd.
pub fn with_command(key: &str) -> String {
    let command = command_key();
    if command == "Ctrl" { format!("Ctrl+{key}") } else { format!("{command}{key}") }
}

/// Something to press, called `name`.
pub fn button(
    key: impl Into<String>,
    name: impl Into<String>,
    pal: &Palette,
    press: impl Fn(&mut Window, &mut Tx) + 'static,
) -> El {
    let name = name.into();
    bare_button(key, name.clone(), press).hover_fill(pal.line).help(name).help_above()
}

/// The same without a tint and a tooltip, for one that says what it is.
pub fn bare_button(
    key: impl Into<String>,
    name: impl Into<String>,
    press: impl Fn(&mut Window, &mut Tx) + 'static,
) -> El {
    el().key(key.into())
        .role("button")
        .label(name.into())
        .focusable(true)
        .preserve_focus_on_press(true)
        .center()
        .radius(5.0)
        .cursor(Cursor::Pointer)
        .on_press(move |w: &mut Window, tx: &mut Tx| press(w, tx))
}

/// The plate of a popup: flat, with an outline.
pub fn popup(key: impl Into<String>, pal: &Palette) -> El {
    col().key(key.into()).padding(4.0).radius(7.0).fill(pal.bg).border(1.0, pal.line).fade()
}

/// Calls `close` for a press outside the popup, other than on what opened it.
pub fn close_outside(popup: El, opener: Option<String>, close: impl Fn(&mut Window) + 'static) -> El {
    popup.on_any_press(move |w: &mut Window, _, p, tx| {
        let inside = (0.0..=p.w).contains(&p.x) && (0.0..=p.h).contains(&p.y);
        if !inside && !opener.as_deref().is_some_and(|key| tx.is_hovered(key)) {
            close(w);
        }
    })
}

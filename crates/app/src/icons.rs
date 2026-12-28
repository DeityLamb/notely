//! The icons of buttons: lines on a 24 unit grid, drawn in the colour of
//! their element.

use rune::Icon;

macro_rules! icons {
    ($($name:ident: $body:literal;)*) => {
        $(pub static $name: Icon = Icon {
            name: stringify!($name),
            view: 24.0,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#,
                $body,
                "</g>"
            ),
        };)*
    };
}

icons! {
    BOLD: r#"<path stroke-width="2.8" d="M6 12h9a4 4 0 0 1 0 8H6V4h8a4 4 0 0 1 0 8"/>"#;
    ITALIC: r#"<path d="M10 4h9M5 20h9M15 4L9 20"/>"#;
    UNDERLINE: r#"<path d="M6 4v6a6 6 0 0 0 12 0V4M4 20h16"/>"#;
    STRIKE: r#"<path d="M16 4H9a3 3 0 0 0-2.8 4M14 12a4 4 0 0 1 0 8H6M4 12h16"/>"#;
    CODE: r#"<path d="M6 8l-4 4 4 4M18 8l4 4-4 4M14.5 4l-5 16"/>"#;
    LINK: r#"<path d="M9 17H7A5 5 0 0 1 7 7h2M15 7h2a5 5 0 0 1 0 10h-2M8 12h8"/>"#;
    UNLINK: r#"<path d="M9 17H7A5 5 0 0 1 7 7h2M15 7h2a5 5 0 0 1 0 10h-2M12 4v16"/>"#;
    OPEN: r#"<path d="M15 3h6v6M10 14L21 3M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/>"#;
    COPY: r#"<path d="M10 8h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H10a2 2 0 0 1-2-2V10a2 2 0 0 1 2-2zM4 16a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2"/>"#;
    PAGE: r#"<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zM14 2v6h6M8 13h8M8 17h5"/>"#;
    TICK: r#"<path d="M4 12l5 5L20 6"/>"#;
    PENCIL: r#"<path d="M17 3a2.8 2.8 0 0 1 4 4L7.5 20.5 2 22l1.5-5.5zM15 5l4 4"/>"#;
    GLOBE: r#"<path d="M12 2a10 10 0 0 1 0 20 10 10 0 0 1 0-20zM12 2a4.5 10 0 0 1 0 20 4.5 10 0 0 1 0-20zM2 12h20"/>"#;
    WRAP: r#"<path d="M3 6h18M3 12h15a3 3 0 0 1 0 6h-4M16 16l-2 2 2 2M3 18h7"/>"#;
    PLUS: r#"<path d="M12 5v14M5 12h14"/>"#;
    SEARCH: r#"<path d="M11 3a8 8 0 0 1 0 16 8 8 0 0 1 0-16zM21 21l-4.3-4.3"/>"#;
    SHUFFLE: r#"<path d="M2 18h2a4 4 0 0 0 3.3-1.7l5.4-8.6A4 4 0 0 1 16 6h6M18 2l4 4-4 4M2 6h2a4 4 0 0 1 3 1.4M22 18h-6a4 4 0 0 1-3-1.4M18 14l4 4-4 4"/>"#;
    CLOCK: r#"<path d="M12 2a10 10 0 0 1 0 20 10 10 0 0 1 0-20zM12 6v6l4 2"/>"#;
    CHECK_WHITE: r##"<path stroke="#ffffff" stroke-width="3" d="M5 12.5l4.5 4.5L19 7.5"/>"##;
}

/// Six dots: the handle a block is dragged by.
pub static GRIP: Icon = Icon {
    name: "GRIP",
    view: 24.0,
    body: r#"<g fill="currentColor"><circle cx="9" cy="5" r="1.8"/><circle cx="15" cy="5" r="1.8"/><circle cx="9" cy="12" r="1.8"/><circle cx="15" cy="12" r="1.8"/><circle cx="9" cy="19" r="1.8"/><circle cx="15" cy="19" r="1.8"/></g>"#,
};

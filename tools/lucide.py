#!/usr/bin/env python3
"""Copies the app's icons out of Lucide (https://lucide.dev), unchanged.

    npm pack lucide-static && tar xzf lucide-static-*.tgz
    tools/lucide.py package

writes crates/app/src/icons.rs and crates/app/icons/LICENSE.txt. To have
another icon, add it to ICONS under the name the app is to use.
"""

import json
import pathlib
import re
import sys

ICONS = {
    "BOLD": "bold",
    "ITALIC": "italic",
    "UNDERLINE": "underline",
    "STRIKE": "strikethrough",
    "CODE": "code",
    "LINK": "link",
    "UNLINK": "unlink",
    "OPEN": "external-link",
    "COPY": "copy",
    "TICK": "check",
    "PENCIL": "pencil",
    "GLOBE": "globe",
    "WRAP": "text-wrap",
    "PLUS": "plus",
    "GRIP": "grip-vertical",
    "SEARCH": "search",
    "SHUFFLE": "shuffle",
    "CLOCK": "clock",
    "PAGE": "file-text",
    "CLOSE": "x",
    "CLOSE_SIDE": "chevrons-right",
    "EXPAND": "maximize-2",
    "SIDE_PEEK": "panel-right",
    "CENTER_PEEK": "square-square",
    "BACK": "chevron-left",
    "FORWARD": "chevron-right",
    "UNFOLDED": "chevron-down",
    "SIDEBAR": "panel-left",
    "NEW_PAGE": "file-plus",
    "MORE": "ellipsis",
    "TRASH": "trash-2",
    "STAR": "star",
    "STAR_OFF": "star-off",
    "LETTERS": "case-sensitive",
}

HEAD = '''//! The icons of buttons, from Lucide {version} (ISC, some of them MIT: see
//! `icons/LICENSE.txt`): lines on a 24 unit grid, drawn in the colour of
//! their element. Written by `tools/lucide.py`, which lists them.

use rune::Icon;

macro_rules! icons {{
    ($($name:ident: $body:literal;)*) => {{
        $(pub static $name: Icon = Icon {{
            name: stringify!($name),
            view: 24.0,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#,
                $body,
                "</g>"
            ),
        }};)*
    }};
}}

icons! {{
'''


def main() -> None:
    package = pathlib.Path(sys.argv[1])
    app = pathlib.Path(__file__).parent.parent / "crates/app"
    version = json.loads((package / "package.json").read_text())["version"]
    lines = [f'    {name}: r#"{shapes(package, icon)}"#;\n' for name, icon in ICONS.items()]
    (app / "src/icons.rs").write_text(HEAD.format(version=version) + "".join(lines) + "}\n")
    (app / "icons").mkdir(exist_ok=True)
    (app / "icons/LICENSE.txt").write_text((package / "LICENSE").read_text())


def shapes(package: pathlib.Path, icon: str) -> str:
    """What is inside the <svg> of an icon."""
    svg = (package / f"icons/{icon}.svg").read_text()
    inside = re.search(r"<svg[^>]*>(.*)</svg>", svg, re.DOTALL)[1]
    return re.sub(r"\s*\n\s*", "", inside).replace(" />", "/>")


if __name__ == "__main__":
    main()

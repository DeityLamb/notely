#!/usr/bin/env python3
"""Lists the files of a built site, for its loading screen and service worker.

    tools/build_info.py www

writes www/pkg/build.js, which sets self.BUILD to
    version   changes whenever any of the files does
    files     SHA-256 of every file the app is made of, by its path
    size      bytes of the program
    download  bytes of the program as the server sends it, compressed
"""

import gzip
import hashlib
import json
import sys
from pathlib import Path


def main() -> None:
    site = Path(sys.argv[1])
    output = site / "pkg/build.js"

    files = {"start.js": sha256(site / "start.js")}
    # The page has the address of its directory, not of index.html.
    files[""] = sha256(site / "index.html")
    for path in sorted((site / "pkg").rglob("*")):
        if path.is_file() and path != output:
            files[path.relative_to(site).as_posix()] = sha256(path)

    program = (site / "pkg/notely_bg.wasm").read_bytes()
    build = {
        "version": hashlib.sha256(json.dumps(files).encode()).hexdigest()[:16],
        "files": files,
        "size": len(program),
        "download": len(gzip.compress(program, 6)),
    }
    output.write_text(f"self.BUILD = {json.dumps(build, indent=2)};\n")


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


if __name__ == "__main__":
    main()

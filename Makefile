TARGET  := wasm32-unknown-unknown
PORT    ?= 8080
# `quick` builds much faster, and is larger and slower to run.
PROFILE ?= release

.PHONY: build serve desktop test test-browser clean

# Browser build. Needs:
#   cargo install wasm-bindgen-cli --version 0.2.129   (same as crates/app/Cargo.toml)
build:
	cargo build --profile $(PROFILE) --target $(TARGET) -p notely-app
	wasm-bindgen target/$(TARGET)/$(PROFILE)/notely.wasm --target web --no-typescript --remove-name-section --remove-producers-section --out-dir www/pkg
	@if [ $(PROFILE) = release ] && command -v wasm-opt >/dev/null; then wasm-opt -Oz --enable-simd --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals --enable-reference-types --enable-multivalue www/pkg/notely_bg.wasm -o www/pkg/notely_bg.wasm; fi
	python3 tools/build_info.py www
	@ls -l www/pkg/notely_bg.wasm | awk '{printf "wasm: %.0f KB\n", $$5 / 1024}'

serve: build
	python3 -m http.server $(PORT) --directory www

# Native desktop app. Stores its document in the user data directory.
desktop:
	cargo run --release -p notely-app

test:
	cargo test --workspace

# The app in a real browser. Needs Node, and CHROME=/path/to/chrome.
test-browser:
	cargo build --profile quick --features probe --target $(TARGET) -p notely-app
	wasm-bindgen target/$(TARGET)/quick/notely.wasm --target web --no-typescript --out-dir target/browser-test/pkg
	cp www/index.html www/start.js www/sw.js target/browser-test/
	python3 tools/build_info.py target/browser-test
	cd tests && npm install --silent --no-audit --no-fund && node browser.mjs ../target/browser-test

clean:
	cargo clean
	rm -rf www/pkg

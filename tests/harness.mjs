// What the browser tests (browser.mjs) are written with: a server of the
// build, a browser, and the app opened in it with ways to use it.
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { chromium } from 'playwright-core';

const { CHROME, SHOTS } = process.env;
const MIME_TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm' };

export const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
export const sha256 = content => createHash('sha256').update(content).digest('hex');

/** Asks again and again until the answer is yes, or too much time has passed. */
export async function until(ask, seconds = 15) {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(100)) {
    if (await ask()) return true;
  }
  return false;
}

/** Serves a directory, as GitHub Pages does. */
export class Site {
  /** Makes the server unreachable. */
  isDown = false;
  /** Other contents for some files, by path. */
  changed = {};
  /** How often each file was sent whole, by path. */
  sent = {};

  constructor(root) {
    this.root = root;
    this.server = http.createServer((request, response) => this.answer(request, response));
  }

  async start() {
    await new Promise(resolve => this.server.listen(0, '127.0.0.1', resolve));
    this.port = this.server.address().port;
    return this;
  }

  stop() {
    this.server.close();
  }

  answer(request, response) {
    if (this.isDown) {
      request.socket.destroy();
      return;
    }
    const { pathname } = new URL(request.url, 'http://localhost');
    const name = decodeURIComponent(pathname).replace(/\/$/, '/index.html');
    const file = path.join(this.root, name);
    if (!file.startsWith(this.root) || !fs.existsSync(file)) {
      response.writeHead(404, { 'content-type': 'text/plain' }).end('nothing here');
      return;
    }

    const content = this.changed[name] ?? fs.readFileSync(file);
    const etag = `"${sha256(content)}"`;
    if (request.headers['if-none-match'] === etag) {
      response.writeHead(304, { etag }).end();
      return;
    }
    this.sent[name] = (this.sent[name] ?? 0) + 1;
    const type = MIME_TYPES[path.extname(file)] ?? 'application/octet-stream';
    response.writeHead(200, { 'content-type': type, 'cache-control': 'max-age=600', etag }).end(content);
  }
}

/** Starts a browser that takes `origin` for one with https. */
export function launchBrowser(origin) {
  return chromium.launch({
    executablePath: CHROME,
    args: [
      '--enable-unsafe-swiftshader',
      `--host-resolver-rules=MAP ${new URL(origin).hostname} 127.0.0.1`,
      `--unsafely-treat-insecure-origin-as-secure=${origin}`,
    ],
  });
}

/** The app in a tab of its own, with storage of its own. */
export class App {
  /** What went wrong in the page, or was logged as an error. */
  errors = [];

  /**
   * Opens the app. `document` is what it finds saved, in its own format; a
   * new user has none.
   */
  static async open(browser, url, { name, document, options }) {
    const context = await browser.newContext({
      viewport: { width: 1000, height: 800 },
      permissions: ['clipboard-read', 'clipboard-write'],
      ...options,
    });
    if (document) {
      await context.addInitScript(document => {
        localStorage.getItem('notely:doc') ?? localStorage.setItem('notely:doc', document);
      }, document);
    }
    const app = new App();
    app.name = name;
    app.context = context;
    app.page = await context.newPage();
    app.cdp = await context.newCDPSession(app.page);
    app.page.on('pageerror', error => app.errors.push(String(error)));
    app.page.on('console', message => message.type() === 'error' && app.errors.push(message.text()));
    await app.goto(url);
    return app;
  }

  async goto(url) {
    await this.page.goto(url);
    await this.started();
  }

  async started() {
    const isStarted = () => window.__notely && document.querySelector('[data-rune-a11y] main');
    await this.page.waitForFunction(isStarted, null, { timeout: 20000 });
    await sleep(500);
  }

  close() {
    return this.context.close();
  }

  // ---- using it ----

  /** Presses keys one after another. */
  async key(...keys) {
    for (const key of keys) {
      await this.page.keyboard.press(key);
      await sleep(70);
    }
  }

  /**
   * Presses the keys of a text in any script. Playwright's own `type` inserts
   * letters it has no key for without a press.
   */
  async type(text, gap = 15) {
    for (const char of text) {
      const isSpace = char === ' ';
      const key = {
        key: char,
        text: char,
        unmodifiedText: char,
        code: isSpace ? 'Space' : '',
        windowsVirtualKeyCode: isSpace ? 32 : 0,
      };
      await this.cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', ...key });
      await this.cdp.send('Input.dispatchKeyEvent', { type: 'keyUp', ...key, text: undefined });
      await sleep(gap);
    }
    await sleep(120);
  }

  /** Clicks in or near a text; see `at`. */
  async click(text, dx, dy, options) {
    await this.page.mouse.click(...(await this.at(text, dx, dy)), options);
    await sleep(220);
  }

  /** Drags from one point to another, with a screenshot before letting go. */
  async drag(from, to, shot) {
    const { mouse } = this.page;
    const middle = [(from[0] + to[0]) / 2, (from[1] + to[1]) / 2];
    await mouse.move(...from);
    await mouse.down();
    await mouse.move(...middle, { steps: 4 });
    await mouse.move(...to, { steps: 4 });
    await sleep(150);
    if (shot) await this.shot(shot);
    await mouse.up();
    await sleep(250);
  }

  /**
   * A point `dx` from the left of where a text is drawn, and `dy` from its top
   * or else at half its height. Not for the block being edited: a text field
   * has its text.
   */
  async at(text, dx = 8, dy) {
    let box;
    await until(async () => (box = await this.box(text)), 1.2);
    if (!box) throw new Error(`no "${text}" on the page`);
    const [x, y, , height] = box;
    return [x + dx, y + (dy ?? height / 2)];
  }

  /** Where a text is drawn, by its element among those for screen readers. */
  box(text) {
    return this.page.evaluate(text => {
      const hasText = element =>
        element.textContent.includes(text) || element.getAttribute('aria-label')?.includes(text);
      const elements = [...document.querySelectorAll('[data-rune-a11y] *')];
      const rect = elements.filter(hasText).at(-1)?.getBoundingClientRect();
      return rect && [rect.x, rect.y, rect.width, rect.height];
    }, text);
  }

  /** Starts again with these saved, by their names in the storage. */
  async store(items) {
    await this.page.evaluate(items => {
      localStorage.clear();
      for (const [name, value] of Object.entries(items)) localStorage.setItem(name, value);
      // What the app has open is not saved over them.
      Storage.prototype.setItem = () => {};
    }, items);
    await this.page.reload();
    await this.started();
  }

  // ---- what it shows ----

  /** The blocks and the selection, as crates/app/src/probe.rs reports them. */
  async state() {
    await sleep(60);
    return this.page.evaluate(() => window.__notely);
  }

  /** The document as it was last saved. */
  async saved() {
    await sleep(700);
    return this.page.evaluate(() => localStorage.getItem('notely:doc'));
  }

  clipboard() {
    return this.page.evaluate(() => navigator.clipboard.readText());
  }

  /** The name of what has the keyboard. */
  focus() {
    return this.page.evaluate(() => document.activeElement?.getAttribute('aria-label'));
  }

  /** What a screen reader was last told to say. */
  said() {
    return this.page.evaluate(() => {
      const texts = [...document.querySelectorAll('[aria-live]')].map(element => element.textContent.trim());
      return texts.filter(Boolean).join(' / ');
    });
  }

  /** What a screen reader finds on the page, as lines of `role name = value`. */
  async tree() {
    await sleep(900);
    const { nodes } = await this.cdp.send('Accessibility.getFullAXTree');
    return nodes
      .filter(node => !node.ignored)
      .map(({ role, name, value }) => `${role?.value} ${name?.value ?? ''}${value ? ` = ${value.value}` : ''}`);
  }

  async has(role, name = '') {
    const lines = await this.tree();
    return lines.some(line => line.startsWith(role) && line.includes(name));
  }

  /**
   * The colours some points of the page have while something is done, for each
   * frame the browser draws.
   */
  async watch(points, act) {
    const frames = [];
    const keep = ({ data, sessionId }) => {
      frames.push(data);
      this.cdp.send('Page.screencastFrameAck', { sessionId }).catch(() => {});
    };
    this.cdp.on('Page.screencastFrame', keep);
    await this.cdp.send('Page.startScreencast', { format: 'png' });
    await sleep(100);
    await act();
    await sleep(500);
    await this.cdp.send('Page.stopScreencast');
    this.cdp.off('Page.screencastFrame', keep);

    // The browser itself reads the pictures, in a tab of its own.
    const reader = await this.context.newPage();
    const colours = await reader.evaluate(
      async ({ frames, points }) => {
        const context = new OffscreenCanvas(1, 1).getContext('2d', { willReadFrequently: true });
        const colours = [];
        for (const frame of frames) {
          const picture = await createImageBitmap(await (await fetch(`data:image/png;base64,${frame}`)).blob());
          const ofFrame = points.map(([x, y]) => {
            context.drawImage(picture, -Math.round(x), -Math.round(y));
            return context.getImageData(0, 0, 1, 1).data.join();
          });
          colours.push(ofFrame);
        }
        return colours;
      },
      { frames, points },
    );
    await reader.close();
    return colours;
  }

  /** Saves a screenshot, if `SHOTS` names a directory for them. */
  async shot(label) {
    if (!SHOTS) return;
    const name = label ? `${this.name}-${label}` : this.name;
    await this.page.screenshot({ path: `${SHOTS}/${name}.png` });
  }
}

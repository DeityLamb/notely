// The app in a real browser: real keys and mouse, and the accessibility tree
// screen readers get. `make test-browser`, or `node browser.mjs DIR [case]`
// for one case of the build in DIR.
import { chromium } from 'playwright-core';
import http from 'node:http'; import fs from 'node:fs'; import path from 'node:path';

const root = path.resolve(process.argv[2] ?? '../target/browser-test'), only = process.argv[3];
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm' };
const server = http.createServer((q, r) => {
  let file = path.join(root, decodeURIComponent(new URL(q.url, 'http://x').pathname)); if (file.endsWith('/')) file += 'index.html';
  if (!file.startsWith(root) || !fs.existsSync(file)) { r.writeHead(404, { 'content-type': 'text/plain' }); return r.end('nothing here'); }
  r.writeHead(200, { 'content-type': TYPES[path.extname(file)] ?? 'application/octet-stream' }); fs.createReadStream(file).pipe(r);
});
await new Promise(ok => server.listen(0, '127.0.0.1', ok));
const url = `http://127.0.0.1:${server.address().port}/`;
const sleep = ms => new Promise(ok => setTimeout(ok, ms));

// A document: the lines of the app's own format (crates/core/src/store.rs).
const doc = (title, ...blocks) => [`notely 2`, title, ...blocks].join('\n');
const PLAIN = '\t\t', BASIC = doc('Title' + PLAIN, 'p00\tstart here\t', 'p00\talpha bravo charlie\t', '200\tSection\t', 'b00\tuno\t', 'b00\ttwo\t', 'b10\tnested\t', 't00\ttask\t', 'p00\tlast words\t');
const cases = {}; const shots = process.env.SHOTS;

async function start(browser, name, seed, options) {
  const context = await browser.newContext({ viewport: { width: 1000, height: 800 }, permissions: ['clipboard-read', 'clipboard-write'], ...options });
  if (seed) await context.addInitScript(seed => localStorage.getItem('notely:doc') ?? localStorage.setItem('notely:doc', seed), seed);
  const page = await context.newPage(); const errors = [];
  page.on('pageerror', e => errors.push(String(e))); page.on('console', m => m.type() === 'error' && errors.push(m.text()));
  await page.goto(url); await page.waitForFunction(() => window.__notely && document.querySelector('[data-rune-a11y] main'), null, { timeout: 15000 }); await sleep(500);
  const cdp = await context.newCDPSession(page);
  const p = { page, context, cdp, errors };
  p.state = async () => { await sleep(60); return page.evaluate(() => window.__notely); };
  p.key = async (...keys) => { for (const k of keys) { await page.keyboard.press(k); await sleep(70); } };
  // Key presses with a character of any layout: Playwright's own `type`
  // inserts letters it has no key for without a press.
  p.type = async (text, gap = 15) => { for (const c of text) { const e = { key: c, text: c, unmodifiedText: c, code: c === ' ' ? 'Space' : '', windowsVirtualKeyCode: c === ' ' ? 32 : 0 };
    await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', ...e }); await cdp.send('Input.dispatchKeyEvent', { type: 'keyUp', ...e, text: undefined }); await sleep(gap); } await sleep(120); };
  // Where a text is drawn, by its element in the page's mirror. Not for the
  // block being edited: a text field has its text.
  p.box = text => page.evaluate(text => { const all = [...document.querySelectorAll('[data-rune-a11y] *')].filter(e => e.textContent.includes(text) || e.getAttribute('aria-label')?.includes(text)); const r = all.at(-1)?.getBoundingClientRect(); return r && [r.x, r.y, r.width, r.height]; }, text);
  p.at = async (text, dx = 8, dy) => { let b; for (let i = 0; i < 12 && !(b = await p.box(text)); i++) await sleep(100); if (!b) throw Error(`no "${text}" on the page`); return [b[0] + dx, b[1] + (dy ?? b[3] / 2)]; };
  p.click = async (text, dx, dy, o) => { await page.mouse.click(...await p.at(text, dx, dy), o); await sleep(220); };
  p.drag = async (a, b, shot) => { await page.mouse.move(...a); await page.mouse.down(); await page.mouse.move((a[0] + b[0]) / 2, (a[1] + b[1]) / 2, { steps: 4 }); await page.mouse.move(...b, { steps: 4 }); await sleep(150); if (shot) await p.shot(shot); await page.mouse.up(); await sleep(250); };
  p.shot = async tag => { if (shots) await page.screenshot({ path: `${shots}/${name}${tag ? '-' + tag : ''}.png` }); };
  p.clipboard = () => page.evaluate(() => navigator.clipboard.readText());
  p.focus = () => page.evaluate(() => document.activeElement?.getAttribute('aria-label'));
  p.said = () => page.evaluate(() => [...document.querySelectorAll('[aria-live]')].map(e => e.textContent.trim()).filter(Boolean).join(' / '));
  p.tree = async () => { await sleep(900); const { nodes } = await cdp.send('Accessibility.getFullAXTree'); return nodes.filter(n => !n.ignored).map(n => `${n.role?.value} ${n.name?.value ?? ''}${n.value ? ' = ' + n.value.value : ''}`); };
  p.has = async (role, name) => (await p.tree()).some(l => l.startsWith(role) && l.includes(name ?? ''));
  p.saved = async () => { await sleep(700); return page.evaluate(() => localStorage.getItem('notely:doc')); };
  return p;
}

cases.typing = [doc('T' + PLAIN, 'p00\t\t'), async (p, ok) => {
  await p.type('Hello, світ'); let s = await p.state(); ok('typing in any script', s.blocks[0] === 'Paragraph|0|Hello, світ', s);
  await p.key('Enter'); await p.type('# Big'); s = await p.state(); ok('# makes a heading', s.blocks[1] === 'H1|0|Big', s.blocks);
  await p.key('Enter'); await p.type('- one'); await p.key('Enter'); await p.type('two'); await p.key('Tab'); s = await p.state(); ok('- makes a list, Enter goes on with it, Tab nests', s.blocks[2] === 'Bullet|0|one' && s.blocks[3] === 'Bullet|1|two', s.blocks);
  await p.key('Shift+Tab', 'Enter', 'Enter'); s = await p.state(); ok('Enter on an empty item leaves the list', s.blocks[4] === 'Paragraph|0|', s.blocks);
  await p.type('[] do it'); s = await p.state(); ok('[] makes a to-do', s.blocks[4] === 'Todo|0|do it', s.blocks);
  await p.key('Control+Enter'); ok('Ctrl+Enter checks it', (await p.saved()).includes('t01\tdo it'), 0);
  await p.key('Enter', 'Backspace'); await p.type('some **bold** and `code`!'); s = await p.state(); ok('** and ` format', s.blocks[5] === 'Paragraph|0|some bold and code!', s.blocks); ok('and are kept', /some bold and code!\t5:0 4:1 5:0 4:16 1:0/.test(await p.saved()), await p.saved());
  await p.key('Enter'); await p.type('```rust'); await p.key('Enter'); await p.type('let x = 1;'); await p.key('Enter'); await p.type('y'); s = await p.state(); ok('``` makes a code block, Enter breaks its line', s.blocks[6] === 'Code|0|let x = 1;\ny', s.blocks);
  await p.key('Control+Enter'); await p.type('--'); await p.type('-'); s = await p.state(); ok('--- makes a divider and goes on after it', s.blocks[7] === 'Divider|0|' && s.blocks[8] === 'Paragraph|0|' && s.sel === '8:0 8:0', s);
  await p.type('a'); await p.key('Shift+Enter'); await p.type('b'); s = await p.state(); ok('Shift+Enter breaks the line', s.blocks[8] === 'Paragraph|0|a\nb', s.blocks); await p.shot();
}];
cases.fast = [doc('T' + PLAIN, 'p00\t\t'), async (p, ok) => {
  const text = 'The quick brown fox jumps over the lazy dog, twice.'; await p.type(text, 0); await sleep(300); let s = await p.state(); ok('no letter of fast typing is lost', s.blocks[0] === 'Paragraph|0|' + text, s.blocks);
  await p.key('Enter'); await p.type('# Head and **bold** on', 0); await sleep(300); s = await p.state(); ok('nor around shortcuts', s.blocks[1] === 'H1|0|Head and bold on', s.blocks);
}];
cases.undo = [doc('T' + PLAIN, 'p00\tstart\t'), async (p, ok) => {
  await p.key('End'); await p.type(' abc'); await p.key('Enter'); await p.type('# x'); await p.key('Control+z', 'Control+z'); let s = await p.state(); ok('undo takes back the heading first', s.blocks[1]?.startsWith('Paragraph|0|#') || s.blocks[1] === 'Paragraph|0|', s.blocks);
  for (let i = 0; i < 6; i++) await p.key('Control+z'); s = await p.state(); ok('and then everything', s.blocks.length === 1 && s.blocks[0] === 'Paragraph|0|start', s.blocks);
  for (let i = 0; i < 8; i++) await p.key('Control+Shift+z'); s = await p.state(); ok('redo brings it back', s.blocks[1] === 'H1|0|x', s.blocks);
}];
cases.arrows = [BASIC, async (p, ok) => {
  await p.key('End', 'ArrowRight'); let s = await p.state(); ok('Right at the end goes to the next block', s.sel === '1:0 1:0', s.sel); await p.key('ArrowLeft'); s = await p.state(); ok('Left comes back', s.sel === '0:10 0:10', s.sel);
  await p.key('ArrowDown'); s = await p.state(); ok('Down keeps the column', /^1:(9|10|11) /.test(s.sel), s.sel); await p.key('ArrowDown', 'ArrowDown', 'ArrowDown'); s = await p.state(); ok('through a shorter line', s.sel.startsWith('4:'), s.sel);
  await p.key('ArrowUp', 'ArrowUp', 'ArrowUp'); s = await p.state(); ok('and back', /^1:(9|10|11) /.test(s.sel), s.sel);
  await p.key('Control+End'); s = await p.state(); ok('Ctrl+End', s.sel === '7:10 7:10', s.sel); await p.key('Control+Home'); s = await p.state(); ok('Ctrl+Home', s.sel === '0:0 0:0', s.sel);
  await p.key('Backspace'); await p.key('ArrowDown', 'Home', 'Backspace'); s = await p.state(); ok('Backspace joins blocks', s.blocks[0] === 'Paragraph|0|start herealpha bravo charlie' && s.sel === '0:10 0:10', s);
  await p.key('End', 'Delete'); s = await p.state(); ok('Delete joins the next', s.blocks[0].endsWith('charlieSection'), s.blocks);
}];
cases.title = [BASIC, async (p, ok) => {
  await p.key('ArrowUp'); ok('Up from the first line goes to the title', await p.focus() === 'Page title', await p.focus()); await p.type(' new'); let s = await p.state(); ok('and types at its end', s.title === 'Title new', s.title);
  await p.key('Enter'); s = await p.state(); ok('Enter goes to the document', s.mode === 'text' && s.sel === '0:0 0:0', s); await p.type('X'); s = await p.state(); ok('typing goes there', s.blocks[0] === 'Paragraph|0|Xstart here' && s.title === 'Title new', s); ok('both are saved', /^notely 2\nTitle new\t/.test(await p.saved()), await p.saved());
  await p.page.reload(); await p.page.waitForFunction(() => window.__notely); await sleep(500); s = await p.state(); ok('and loaded', s.title === 'Title new' && s.blocks[0] === 'Paragraph|0|Xstart here', s);
}];
cases.slash = [doc('T' + PLAIN, 'p00\t\t', 'p00\tafter\t'), async (p, ok) => {
  await p.type('/'); ok('/ opens the menu', await p.has('listbox', 'Block types'), 0); await p.shot(); await p.type('quo'); await p.key('Enter'); await p.type('said'); let s = await p.state(); ok('typing filters it, Enter takes the entry', s.blocks[0] === 'Quote|0|said', s.blocks);
  await p.key('Enter'); await p.type('/'); await p.key('ArrowDown', 'ArrowDown', 'Enter'); await p.type('h'); s = await p.state(); ok('arrows move in it', s.blocks[1] === 'H2|0|h', s.blocks);
  await p.key('Enter'); await p.type('/to-do'); await sleep(1100); await p.click('To-do list'); await p.type('t'); s = await p.state(); ok('a click takes an entry', s.blocks[2] === 'Todo|0|t', s.blocks);
  await p.key('Enter'); await p.type('a/b /zzz'); ok('no menu inside a word or without a match', !await p.has('listbox'), 0); await p.key('Enter'); await p.type('/'); await p.key('Escape'); await p.key('Enter'); s = await p.state(); ok('Escape closes it', s.blocks.some(b => b === 'Todo|0|/'), s.blocks);
}];
cases.across = [BASIC, async (p, ok) => {
  await p.key('End', 'Shift+ArrowDown'); let s = await p.state(); ok('Shift+Down goes on into the next block', s.mode === 'across' && /^0:10 1:/.test(s.sel), s); ok('and is announced', /selected, 2 blocks/.test(await p.said()), await p.said()); ok('a text field keeps the keyboard', await p.focus() === 'Selected text', await p.focus());
  await p.key('Shift+ArrowDown', 'Shift+ArrowDown'); await p.type('Їж'); s = await p.state(); ok('typing replaces the selection', s.blocks[0].startsWith('Paragraph|0|start hereЇж') && s.blocks.length === 6, s.blocks);
  await p.key('Control+z', 'Control+z'); s = await p.state(); ok('undo restores it', s.blocks.length === 8, s.blocks);
  await p.click('alpha bravo', 60); await p.key('Shift+End', 'Shift+ArrowRight', 'Shift+ArrowRight', 'Control+b'); s = await p.state(); ok('bold keeps the selection', s.mode === 'across', s); ok('and applies to both', /charlie\t\d+:0 \d+:1\n200\tS/.test(await p.saved()), await p.saved());
  await p.key('Backspace'); s = await p.state(); ok('Backspace deletes it', /^Paragraph\|0\|alpha.*ection$/.test(s.blocks[1]), s.blocks);
}];
const FAMILY = '👨‍👩‍👧', BYTES = Buffer.byteLength(FAMILY);
cases.emoji = [doc('T' + PLAIN, `p00\tab\t`, `p00\t${FAMILY}${FAMILY}c\t`), async (p, ok) => {
  await p.key('End', 'Shift+ArrowRight', 'Shift+ArrowRight'); let s = await p.state(); ok('Shift+Right across blocks takes an emoji whole', s.sel === `0:2 1:${BYTES}`, s.sel);
  await p.key('Shift+ArrowRight'); s = await p.state(); ok('and the next', s.sel === `0:2 1:${2 * BYTES}`, s.sel); await p.key('Shift+ArrowLeft'); s = await p.state(); ok('Shift+Left gives one back', s.sel === `0:2 1:${BYTES}`, s.sel);
  await p.key('Backspace'); s = await p.state(); ok('and what is left is whole', s.blocks.join() === `Paragraph|0|ab${FAMILY}c`, s.blocks);
}];
cases.mouse = [BASIC, async (p, ok) => {
  const [x0, y0] = await p.at('alpha bravo', 0);
  await p.click('alpha bravo', 50); let s = await p.state(); ok('a click puts the caret there', /^1:[5-8] /.test(s.sel) && s.mode === 'text', s);
  await p.type('1'); await p.page.mouse.click(x0 + 90, y0); await sleep(200); await p.type('2'); s = await p.state(); ok('and again in the same block', /^Paragraph\|0\|.*1.*2/.test(s.blocks[1]), s); await p.key('Control+z', 'Control+z');
  await p.click('last words', 10, null, { clickCount: 2 }); s = await p.state(); ok('a double-click selects a word', s.sel === '7:0 7:4', s.sel); ok('and shows the toolbar', await p.has('toolbar', 'Formatting'), 0); await p.shot('toolbar');
  await p.drag(await p.at('uno', 10), await p.at('task', 20), 'drag'); s = await p.state(); ok('a drag selects across blocks', s.mode === 'across' && /^3:\d+ 6:\d+$/.test(s.sel), s); await p.shot('across');
  await p.click('Section', 5); await p.page.keyboard.down('Shift'); await p.click('nested', 30); await p.page.keyboard.up('Shift'); s = await p.state(); ok('Shift+click extends', s.mode === 'across' && /^2:\d+ 5:\d+$/.test(s.sel), s);
  const [x, y] = await p.at('last words'); await p.page.mouse.click(x + 40, y + 120); await sleep(250); s = await p.state(); ok('a click below adds a paragraph', s.blocks.length === 9 && s.sel === '8:0 8:0', s);
  await p.page.mouse.click(...await p.at('task', -14)); await sleep(200); ok('the checkbox checks', (await p.saved()).includes('t01\ttask'), 0);
}];
cases.blocks = [BASIC, async (p, ok) => {
  await p.key('Control+a', 'Control+a'); let s = await p.state(); ok('Ctrl+A twice selects every block', s.mode === 'blocks 0 7', s); await p.key('Escape'); s = await p.state(); ok('Escape returns to the text', s.mode === 'text', s);
  // A box drawn beside the text.
  const [x, y] = await p.at('alpha bravo', -30); const [, y2] = await p.at('uno'); await p.drag([x - 60, y - 4], [x + 80, y2], 'box'); s = await p.state(); ok('a box beside the text selects blocks', s.mode === 'blocks 1 3', s);
  await p.key('Shift+ArrowDown'); s = await p.state(); ok('Shift+Down extends', s.mode === 'blocks 1 4', s); await p.key('ArrowDown'); s = await p.state(); ok('Down moves', s.mode === 'blocks 5 5', s);
  await p.key('Control+Shift+ArrowUp'); s = await p.state(); ok('Ctrl+Shift+Up moves the block', s.blocks[4].endsWith('nested') && s.mode === 'blocks 4 4', s); await p.key('Control+Shift+Digit1'); s = await p.state(); ok('a shortcut changes its type', s.blocks[4].startsWith('H1'), s.blocks);
  await p.key('Backspace'); s = await p.state(); ok('Backspace deletes it', s.blocks.length === 7 && !s.blocks.some(b => b.includes('nested')), s.blocks);
}];
cases.handles = [BASIC, async (p, ok) => {
  let [x, y] = await p.at('alpha bravo', 0); await p.page.mouse.move(x + 20, y); await sleep(350); await p.shot(); await p.page.mouse.click(x - 14, y); await sleep(200); let s = await p.state(); ok('a click on the grip selects the block', s.mode === 'blocks 1 1', s);
  const [, end] = await p.at('last words', 0); await p.page.mouse.move(x + 20, y); await sleep(200); await p.drag([x - 14, y], [x + 40, end + 30], 'drag'); s = await p.state(); ok('a drag moves it', s.blocks.at(-1).endsWith('charlie') && s.mode === 'blocks 7 7', s);
  await sleep(1200); [x, y] = await p.at('Section', 0); await p.page.mouse.move(x + 20, y); await sleep(250); await p.page.mouse.click(x - 33, y); await sleep(200); await p.type('new'); s = await p.state(); ok('+ adds a block below', s.blocks[2] === 'Paragraph|0|new', s.blocks);
  await sleep(1200); [x, y] = await p.at('uno', -26); await p.page.mouse.move(x + 40, y); await sleep(250); await p.page.mouse.move(x - 14, y); await p.page.mouse.down(); await p.page.mouse.move(x, y + 90, { steps: 4 }); await p.key('Escape'); await p.page.mouse.up(); await sleep(150); const after = await p.state(); ok('Escape cancels a drag', after.blocks.join() === s.blocks.join(), after.blocks);
}];
cases.toolbar = [BASIC, async (p, ok) => {
  await p.click('alpha bravo', 10, null, { clickCount: 2 }); await p.click('Bold'); await p.click('Strikethrough'); ok('buttons format, one after the other', /alpha bravo charlie\t5:9/.test(await p.saved()), await p.saved());
  await p.click('Color'); await sleep(200); await p.shot('colors'); await p.click('Red text', 16); ok('a colour', /charlie\t5:9\.9\.0/.test(await p.saved()), await p.saved()); await p.click('Color'); ok('is kept under Recently used', (await p.tree()).filter(l => l === 'button Red text').length === 2, 0); await p.key('Escape');
  await p.click('Link'); await sleep(150); ok('Link asks for the address', await p.focus() === 'Link address', await p.focus()); await p.shot('link'); await p.type('example.com'); await p.key('Enter'); ok('Enter applies it', /5:9\.9\.0:0.*\texample\.com/.test(await p.saved()), await p.saved()); let s = await p.state(); ok('and returns to the text', s.mode === 'text' && s.sel === '1:5 1:5', s);
  await p.key('Control+k'); await sleep(150); ok('Ctrl+K in a link edits it', await p.focus() === 'Link address', await p.focus()); await p.key('Escape'); await p.type('!'); s = await p.state(); ok('Escape leaves it as it was', s.blocks[1] === 'Paragraph|0|alpha! bravo charlie', s.blocks);
}];
cases.link = [doc('T' + PLAIN, 'p00\tstart\t', 'p00\tsee the link here\t8:0 4:0:0 5:0\thttps://example.com/page'), async (p, ok) => {
  ok('links are links', await p.has('link', 'link'), 0); const at = await p.at('link', 10); await p.page.mouse.move(...at, { steps: 3 }); await sleep(700); ok('hovering shows the address', await p.has('button', 'Edit link'), 0); await p.shot('hover');
  await p.click('Copy link'); ok('Copy link', await p.clipboard() === 'https://example.com/page', await p.clipboard()); await p.click('Edit link'); await p.key('Control+a'); await p.type('b.org'); await p.key('Enter'); ok('Edit link', (await p.saved()).endsWith('\tb.org'), await p.saved());
  await p.page.mouse.move(400, 700, { steps: 3 }); await sleep(700); ok('leaving hides it', !await p.has('button', 'Edit link'), 0); await p.click('start', 5); await p.page.mouse.move(...at, { steps: 3 }); await sleep(700); await p.click('Remove link'); ok('Remove link', /see the link here\t$/.test(await p.saved()), await p.saved());
}];
cases.open = [doc('T' + PLAIN, 'p00\tstart\t', 'p00\tsee the link here\t8:0 4:0:0 5:0\t' + url + 'other'), async (p, ok) => {
  const opened = p.context.waitForEvent('page', { timeout: 4000 }).catch(() => null); await p.click('link', 10); const page = await opened; ok('a click opens the link in a new tab', page?.url().endsWith('/other'), page?.url()); p.errors.length = 0;
}];
cases.clipboard = [BASIC, async (p, ok) => {
  await p.drag(await p.at('alpha bravo', 1), await p.at('two', 30)); await p.key('Control+c'); let text = await p.clipboard(); ok('copies Markdown', /charlie\n\n## Section\n\n- uno\n- two/.test(text), text);
  await p.key('Control+x'); let s = await p.state(); ok('cuts', s.blocks.length === 5, s.blocks); await p.key('Control+v'); s = await p.state(); ok('pastes blocks', s.blocks.includes('H2|0|Section') && s.blocks.includes('Bullet|0|two'), s.blocks);
  await p.click('last words', 10, null, { clickCount: 2 }); await p.key('Control+c'); text = await p.clipboard(); ok('copies inside a block', text === 'last', text); await p.key('End', 'Control+v'); s = await p.state(); ok('and pastes into the line', s.blocks.at(-1).endsWith('last wordslast'), s.blocks);
  await p.key('Control+a', 'Control+a', 'Control+c'); text = await p.clipboard(); ok('copies whole blocks', text.startsWith('start here') && text.trimEnd().endsWith('last wordslast'), text);
}];
cases.code = [doc('T' + PLAIN, 'p00\tstart\t', 'c00rust\tfn main() { let a_long_name = "a line that is far wider than the page and so has to wrap or scroll sideways"; }\\nx\t', 'p00\tend\t'), async (p, ok) => {
  await p.click('fn main', 20, 10); await p.key('Control+Home'); await p.click('fn main', 20, 10); await p.key('Home', 'Tab'); let s = await p.state(); ok('Tab indents code', s.blocks[1].startsWith('Code|0|  fn'), s.blocks);
  await p.page.mouse.move(...await p.at('end', 5)); await p.click('Wrap lines'); ok('lines stop wrapping', (await p.saved()).includes('c01rust'), 0); await p.shot('nowrap'); await p.click('Copy code'); ok('Copy code', (await p.clipboard()).startsWith('  fn main'), 0);
  await p.click('Language'); await sleep(150); ok('the language list opens', await p.focus() === 'Search languages', await p.focus()); await p.shot('languages'); await p.type('pyt'); await p.key('Enter'); ok('and sets the language', (await p.saved()).includes('c01python'), await p.saved());
}];
cases.math = [doc('T' + PLAIN, 'p00\tstart\t', 'm00\te=mc^2\t', 'd00\t\t', 'p00\tend\t'), async (p, ok) => {
  await p.key('End', 'ArrowDown'); let s = await p.state(); ok('Down selects a formula as a block', s.mode === 'blocks 1 1', s); await p.key('ArrowDown'); s = await p.state(); ok('then the divider', s.mode === 'blocks 2 2', s); await p.key('ArrowDown'); s = await p.state(); ok('then goes on to the text', s.mode === 'text' && s.sel.startsWith('3:0'), s);
  await p.key('ArrowUp', 'ArrowUp', 'Enter'); await sleep(200); ok('Enter opens its TeX', await p.focus() === 'TeX', await p.focus()); await p.type('+1'); s = await p.state(); ok('typing changes the formula', s.blocks[1] === 'Math|0|e=mc^2+1', s.blocks); ok('which is described', await p.has('image', 'Equation: e=mc^2+1'), 0); await p.shot('edit');
  await p.type('\\frac{'); ok('invalid TeX says why', (await p.tree()).filter(l => /StaticText/.test(l)).length > 0 && await p.has('image', 'Equation: e=mc^2+1'), 0); await p.shot('invalid'); await p.key('Escape'); s = await p.state(); ok('Escape selects the block', s.mode === 'blocks 1 1', s);
  await p.click('equation', 60); await sleep(200); ok('a click opens it', await p.focus() === 'TeX', await p.focus()); await p.key('Enter'); await p.type('after'); s = await p.state(); ok('Enter goes on below', s.blocks[2] === 'Paragraph|0|after', s.blocks);
  await p.key('Enter'); await p.type('$$ '); s = await p.state(); ok('$$ and a space start one', s.blocks[3].startsWith('Math') && s.mode === 'math', s);
}];
cases.structure = [doc('T' + PLAIN, 'b00\tone\t', 'b10\tinner\t', 'b00\ttwo\t', 'm00\tx^2\t', 'p00\tafter\t', 'c00\tfoo\\nbar\t'), async (p, ok) => {
  await p.key('Control+Shift+ArrowDown'); let s = await p.state(); ok('a block moves with what is nested in it', s.blocks.slice(0, 3).join() === 'Bullet|0|two,Bullet|0|one,Bullet|1|inner' && s.sel.startsWith('1:'), s);
  await p.key('Tab'); s = await p.state(); ok('and is nested with it', s.blocks.slice(1, 3).join() === 'Bullet|1|one,Bullet|2|inner', s.blocks); await p.key('Shift+Tab'); s = await p.state(); ok('and back', s.blocks.slice(1, 3).join() === 'Bullet|0|one,Bullet|1|inner', s.blocks);
  await p.click('after', 5); await p.key('Home', 'Backspace'); await sleep(200); s = await p.state(); ok('Backspace after a formula goes to it, and leaves both as they are', s.blocks[3] === 'Math|0|x^2' && s.blocks[4] === 'Paragraph|0|after' && s.mode === 'math', s); await p.key('Escape');
  await p.click('foo', 5, 10); await p.key('Control+a', 'Tab'); s = await p.state(); ok('Tab indents the selected lines of code', s.blocks[5] === 'Code|0|  foo\n  bar', s.blocks); await p.key('Shift+Tab'); s = await p.state(); ok('Shift+Tab takes that back', s.blocks[5] === 'Code|0|foo\nbar', s.blocks);
}];
const NEWER = 'notely 9\nsaved by a later version';
cases.unreadable = [NEWER, async (p, ok) => {
  ok('the log says so', p.errors.length === 1 && p.errors[0].includes('could not read'), p.errors); p.errors.length = 0;
  await p.type('x'); ok('the document is saved', (await p.saved()).startsWith('notely 2'), await p.saved()); const kept = await p.page.evaluate(() => localStorage.getItem('notely:unreadable.notely')); ok('and the one that could not be read is kept', kept === NEWER, kept);
}];
cases.page = [doc('Title' + PLAIN, 'p00\tstart\t'), async (p, ok) => {
  await p.click('Add cover'); await sleep(1200); await p.click('Add icon'); let saved = await p.saved(); ok('adds a cover and an icon', /^notely 2\nTitle\t[^\t]+\t[a-z]+\n/.test(saved), saved);
  await p.page.mouse.move(600, 100); await sleep(250); await p.click('Change cover'); await p.shot('covers'); await p.click('mint cover', 30); await p.key('Escape'); ok('Change cover', /\tmint\n/.test(await p.saved()), 0);
  await p.click('Page icon', 30); await sleep(400); ok('the icon opens the picker', await p.focus() === 'Filter emoji', await p.focus()); await p.shot('emoji'); await p.type('rocket'); await sleep(200); await p.shot('filter'); await p.key('Enter'); ok('Enter takes the first match', /Title\t\S*🚀/.test(await p.saved()), await p.saved());
  await p.click('Page icon', 30); await sleep(300); await p.click('Flags', 10); await sleep(300); await p.shot('flags'); ok('a category button goes there', await p.has('button', 'flag: '), 0); await p.click('Remove icon'); ok('Remove', /Title\t\t/.test(await p.saved()), await p.saved());
  await p.page.mouse.click(300, 60); await sleep(200); await p.type('x'); ok('a press on the cover leaves the keyboard in the text', (await p.state()).blocks[0].includes('x'), await p.state()); await p.page.mouse.move(600, 100); await sleep(200); await p.click('Remove'); ok('and the cover', /Title\t\t\n/.test(await p.saved()), await p.saved());
}];
cases.ime = [BASIC, async (p, ok) => {
  await p.key('End'); await p.cdp.send('Input.imeSetComposition', { text: 'にほ', selectionStart: 2, selectionEnd: 2 }); await sleep(150); let s = await p.state(); ok('a composition is not in the document yet', s.blocks[0] === 'Paragraph|0|start here', s.blocks); await p.shot(); await p.cdp.send('Input.insertText', { text: '日本' }); await sleep(250); s = await p.state(); ok('what is composed is', s.blocks[0] === 'Paragraph|0|start here日本', s.blocks);
  await p.key('Shift+ArrowDown'); await p.cdp.send('Input.insertText', { text: '語' }); await sleep(300); s = await p.state(); ok('and replaces a selection across blocks', s.blocks[0].startsWith('Paragraph|0|start here日本語') && s.blocks.length === 7, s.blocks);
}];
cases.tree = [BASIC, async (p, ok) => {
  const t = await p.tree(); const has = (...l) => l.every(l => t.some(x => x.startsWith(l)));
  ok('title, headings, lists and to-dos are what they are', has('heading Title', 'heading Section', 'list', 'listitem', 'checkbox Done', 'main Document'), t); ok('the text being edited is in a field', has('textbox Text = start here'), t.filter(l => /textbox/.test(l))); ok('no block is a button', !t.some(l => /^button .*(alpha|uno|last)/.test(l)), t.filter(l => /button/.test(l)));
  await p.key('ArrowDown', 'ArrowDown'); ok('a new block is read out', /Section/.test(await p.said()), await p.said()); ok('a heading stays one while edited', await p.has('heading Section') , 0);
}];
cases.touch = [doc('T' + PLAIN, ...Array.from({ length: 40 }, (_, i) => `p00\tline ${i} of many\t`)), async (p, ok) => {
  await p.page.touchscreen.tap(...await p.at('line 3 of', 30)); await sleep(400); let s = await p.state(); ok('a tap puts the caret there', /^3:[1-9]/.test(s.sel), s.sel); await p.type('Q'); s = await p.state(); ok('and typing goes there', s.blocks[3].includes('Q'), s.blocks[3]); const { sel } = s;
  const touch = (type, y) => p.cdp.send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchEnd' ? [] : [{ x: 200, y }] }); const [, y] = await p.at('line 9 of'); await touch('touchStart', y); for (let i = 1; i <= 10; i++) { await touch('touchMove', y - i * 25); await sleep(16); } await touch('touchEnd'); await sleep(1500);
  s = await p.state(); ok('a swipe scrolls and leaves the caret', s.sel === sel && (await p.at('line 9 of'))[1] < y - 100, [sel, s.sel]);
}, { viewport: { width: 412, height: 800 }, hasTouch: true, isMobile: true }];
const long = Array.from({ length: 3000 }, (_, i) => i % 25 === 0 ? `200\tPart ${i / 25}\t` : `p00\tParagraph ${i} with a sentence of ordinary length, so that it wraps on to a second line of the page every time.\t`);
cases.long = [doc('Long' + PLAIN, ...long), async (p, ok, say) => {
  const time = async (what, f, most) => { const n = 12, from = Date.now(); for (let i = 0; i < n; i++) { await f(i); await p.page.evaluate(() => new Promise(ok => requestAnimationFrame(() => requestAnimationFrame(ok)))); } const ms = (Date.now() - from) / n; say(`${what}: ${ms.toFixed(0)} ms`); ok(`${what} takes under ${most} ms in 3000 blocks`, ms < most, ms); };
  await time('a letter', () => p.page.keyboard.press('x'), 150); await time('a new block', () => p.page.keyboard.press('Enter'), 200); await time('scrolling', () => p.page.mouse.wheel(0, 300), 150);
}];

const names = Object.keys(cases).filter(n => !only || n.includes(only)), results = {};
async function one(browser, name) {
  const out = results[name] = []; let p; const ok = (what, pass, saw) => out.push([!!pass, pass ? what : `${what}\n         saw ${JSON.stringify(saw)?.slice(0, 700)}`]);
  try { p = await start(browser, name, cases[name][0], cases[name][2]); await Promise.race([cases[name][1](p, ok, note => out.push([null, note])), sleep(45000).then(() => { throw Error('took too long'); })]); }
  catch (e) { out.push([false, 'stopped: ' + e.message.split('\n')[0]]); }
  if (p?.errors.length) out.push([false, 'errors in the console: ' + p.errors.slice(0, 2).join(' | ').slice(0, 500)]);
  await p?.context.close();
}
// Each worker has a browser of its own: letters sent to a page in the
// background are lost, and so is the clipboard to whoever writes last. The
// case that measures time runs alone.
const queue = names.filter(n => n !== 'long'), workers = Math.min(queue.length, Number(process.env.WORKERS ?? 5));
const launch = () => chromium.launch({ executablePath: process.env.CHROME, args: ['--enable-unsafe-swiftshader'] });
await Promise.all(Array.from({ length: workers }, async () => { const browser = await launch(); for (let n; (n = queue.shift());) await one(browser, n); await browser.close(); }));
if (names.includes('long')) { const browser = await launch(); await one(browser, 'long'); await browser.close(); }
server.close();
let failed = 0;
for (const n of names) { console.log(n); for (const [pass, what] of results[n]) { if (pass === false) failed++; console.log(`  ${pass === null ? '    ' : pass ? 'ok  ' : 'FAIL'} ${what}`); } }
console.log(failed ? `${failed} failed` : 'all passed'); process.exit(failed ? 1 : 0);

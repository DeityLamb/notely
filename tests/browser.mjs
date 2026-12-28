// The app in a real browser: real keys and mouse, and the accessibility tree
// screen readers get. `make test-browser`, or `node browser.mjs DIR [test]`
// for the tests of the build in DIR with that name.
import fs from 'node:fs';
import path from 'node:path';
import { App, launchBrowser, sha256, Site, sleep, until } from './harness.mjs';

const [root = '../target/browser-test', only = ''] = process.argv.slice(2);
/** Letters sent to a page in the background are lost, so each has a browser. */
const WORKERS = Number(process.env.WORKERS ?? 5);

const site = await new Site(path.resolve(root)).start();
const url = `http://127.0.0.1:${site.port}/`;
// The app saves itself for later visits only where it is not worked on.
const savingSite = await new Site(path.resolve(root)).start();
const savingUrl = `http://notely.test:${savingSite.port}/`;

/** A document in the app's own format (crates/core/src/store.rs). */
const doc = (title, ...blocks) => ['notely 2', title, ...blocks].join('\n');
/** After the title of a page: it has no icon and no cover. */
const PLAIN = '\t\t';
const BASIC = doc(
  'Title' + PLAIN,
  'p00\tstart here\t',
  'p00\talpha bravo charlie\t',
  '200\tSection\t',
  'b00\tuno\t',
  'b00\ttwo\t',
  'b10\tnested\t',
  't00\ttask\t',
  'p00\tlast words\t',
);

const TALL = doc('Tall' + PLAIN, ...Array.from({ length: 80 }, (_, i) => `p00\tline ${i}.\t`));

const tests = [];

/**
 * Adds a test, which opens the app with `document` saved. `run` gets the app,
 * a `check(what, passed, saw)`, and a `note(text)` for the results.
 */
function test(name, document, run, options) {
  tests.push({ name, document, run, options });
}

test('typing', doc('T' + PLAIN, 'p00\t\t'), async (app, check) => {
  await app.type('Hello, світ');
  let s = await app.state();
  check('typing in any script', s.blocks[0] === 'Paragraph|0|Hello, світ', s);

  await app.key('Enter');
  await app.type('# Big');
  s = await app.state();
  check('# makes a heading', s.blocks[1] === 'H1|0|Big', s.blocks);

  await app.key('Enter');
  await app.type('- one');
  await app.key('Enter');
  await app.type('two');
  await app.key('Tab');
  s = await app.state();
  check(
    '- makes a list, Enter goes on with it, Tab nests',
    s.blocks[2] === 'Bullet|0|one' && s.blocks[3] === 'Bullet|1|two',
    s.blocks,
  );

  await app.key('Shift+Tab', 'Enter', 'Enter');
  s = await app.state();
  check('Enter on an empty item leaves the list', s.blocks[4] === 'Paragraph|0|', s.blocks);

  await app.type('[] do it');
  s = await app.state();
  check('[] makes a to-do', s.blocks[4] === 'Todo|0|do it', s.blocks);

  await app.key('Control+Enter');
  check('Ctrl+Enter checks it', (await app.saved()).includes('t01\tdo it'));

  await app.key('Enter', 'Backspace');
  await app.type('some **bold** and `code`!');
  s = await app.state();
  check('** and ` format', s.blocks[5] === 'Paragraph|0|some bold and code!', s.blocks);
  check('and are kept', /some bold and code!\t5:0 4:1 5:0 4:16 1:0/.test(await app.saved()), await app.saved());

  await app.key('Enter');
  await app.type('```rust');
  await app.key('Enter');
  await app.type('let x = 1;');
  await app.key('Enter');
  await app.type('y');
  s = await app.state();
  check('``` makes a code block, Enter breaks its line', s.blocks[6] === 'Code|0|let x = 1;\ny', s.blocks);

  await app.key('Control+Enter');
  await app.type('--');
  await app.type('-');
  s = await app.state();
  check(
    '--- makes a divider and goes on after it',
    s.blocks[7] === 'Divider|0|' && s.blocks[8] === 'Paragraph|0|' && s.sel === '8:0 8:0',
    s,
  );

  await app.type('a');
  await app.key('Shift+Enter');
  await app.type('b');
  s = await app.state();
  check('Shift+Enter breaks the line', s.blocks[8] === 'Paragraph|0|a\nb', s.blocks);

  await app.shot();
});

test('fast', doc('T' + PLAIN, 'p00\t\t'), async (app, check) => {
  const text = 'The quick brown fox jumps over the lazy dog, twice.';
  await app.type(text, 0);
  await sleep(300);
  let s = await app.state();
  check('no letter of fast typing is lost', s.blocks[0] === 'Paragraph|0|' + text, s.blocks);

  await app.key('Enter');
  await app.type('# Head and **bold** on', 0);
  await sleep(300);
  s = await app.state();
  check('nor around shortcuts', s.blocks[1] === 'H1|0|Head and bold on', s.blocks);
});

test('undo', doc('T' + PLAIN, 'p00\tstart\t'), async (app, check) => {
  await app.key('End');
  await app.type(' abc');
  await app.key('Enter');
  await app.type('# x');
  await app.key('Control+z', 'Control+z');
  let s = await app.state();
  check(
    'undo takes back the heading first',
    s.blocks[1]?.startsWith('Paragraph|0|#') || s.blocks[1] === 'Paragraph|0|',
    s.blocks,
  );

  for (let i = 0; i < 6; i++) await app.key('Control+z');
  s = await app.state();
  check('and then everything', s.blocks.length === 1 && s.blocks[0] === 'Paragraph|0|start', s.blocks);

  for (let i = 0; i < 8; i++) await app.key('Control+Shift+z');
  s = await app.state();
  check('redo brings it back', s.blocks[1] === 'H1|0|x', s.blocks);
});

test('arrows', BASIC, async (app, check) => {
  await app.key('End', 'ArrowRight');
  let s = await app.state();
  check('Right at the end goes to the next block', s.sel === '1:0 1:0', s.sel);

  await app.key('ArrowLeft');
  s = await app.state();
  check('Left comes back', s.sel === '0:10 0:10', s.sel);

  await app.key('ArrowDown');
  s = await app.state();
  check('Down keeps the column', /^1:(9|10|11) /.test(s.sel), s.sel);

  await app.key('ArrowDown', 'ArrowDown', 'ArrowDown');
  s = await app.state();
  check('through a shorter line', s.sel.startsWith('4:'), s.sel);

  await app.key('ArrowUp', 'ArrowUp', 'ArrowUp');
  s = await app.state();
  check('and back', /^1:(9|10|11) /.test(s.sel), s.sel);

  await app.key('Control+End');
  s = await app.state();
  check('Ctrl+End', s.sel === '7:10 7:10', s.sel);

  await app.key('Control+Home');
  s = await app.state();
  check('Ctrl+Home', s.sel === '0:0 0:0', s.sel);

  await app.key('Backspace');
  await app.key('ArrowDown', 'Home', 'Backspace');
  s = await app.state();
  check(
    'Backspace joins blocks',
    s.blocks[0] === 'Paragraph|0|start herealpha bravo charlie' && s.sel === '0:10 0:10',
    s,
  );

  await app.key('End', 'Delete');
  s = await app.state();
  check('Delete joins the next', s.blocks[0].endsWith('charlieSection'), s.blocks);
});

test('title', BASIC, async (app, check) => {
  await app.key('ArrowUp');
  check('Up from the first line goes to the title', (await app.focus()) === 'Page title', await app.focus());

  await app.type(' new');
  let s = await app.state();
  check('and types at its end', s.title === 'Title new', s.title);

  await app.key('Enter');
  s = await app.state();
  check('Enter goes to the document', s.mode === 'text' && s.sel === '0:0 0:0', s);

  await app.type('X');
  s = await app.state();
  check('typing goes there', s.blocks[0] === 'Paragraph|0|Xstart here' && s.title === 'Title new', s);
  check('both are saved', /^notely 2\nTitle new\t/.test(await app.saved()), await app.saved());

  await app.page.reload();
  await app.page.waitForFunction(() => window.__notely);
  await sleep(500);
  s = await app.state();
  check('and loaded', s.title === 'Title new' && s.blocks[0] === 'Paragraph|0|Xstart here', s);
});

test('slash', doc('T' + PLAIN, 'p00\t\t', 'p00\tafter\t'), async (app, check) => {
  await app.type('/');
  check('/ opens the menu', await app.has('listbox', 'Block types'));

  await app.shot();
  await app.type('quo');
  await app.key('Enter');
  await app.type('said');
  let s = await app.state();
  check('typing filters it, Enter takes the entry', s.blocks[0] === 'Quote|0|said', s.blocks);

  await app.key('Enter');
  await app.type('/');
  await app.key('ArrowDown', 'ArrowDown', 'Enter');
  await app.type('h');
  s = await app.state();
  check('arrows move in it', s.blocks[1] === 'H2|0|h', s.blocks);

  await app.key('Enter');
  await app.type('/to-do');
  await sleep(1100);
  await app.click('To-do list');
  await app.type('t');
  s = await app.state();
  check('a click takes an entry', s.blocks[2] === 'Todo|0|t', s.blocks);

  await app.key('Enter');
  await app.type('a/b /zzz');
  check('no menu inside a word or without a match', !(await app.has('listbox')));

  await app.key('Enter');
  await app.type('/');
  await app.key('Escape');
  await app.key('Enter');
  s = await app.state();
  check(
    'Escape closes it',
    s.blocks.some(b => b === 'Todo|0|/'),
    s.blocks,
  );
});

test('across', BASIC, async (app, check) => {
  await app.key('End', 'Shift+ArrowDown');
  let s = await app.state();
  check('Shift+Down goes on into the next block', s.mode === 'across' && /^0:10 1:/.test(s.sel), s);
  check('and is announced', /selected, 2 blocks/.test(await app.said()), await app.said());
  check('a text field keeps the keyboard', (await app.focus()) === 'Selected text', await app.focus());

  await app.key('Shift+ArrowDown', 'Shift+ArrowDown');
  await app.type('Їж');
  s = await app.state();
  check(
    'typing replaces the selection',
    s.blocks[0].startsWith('Paragraph|0|start hereЇж') && s.blocks.length === 6,
    s.blocks,
  );

  await app.key('Control+z', 'Control+z');
  s = await app.state();
  check('undo restores it', s.blocks.length === 8, s.blocks);

  await app.click('alpha bravo', 60);
  await app.key('Shift+End', 'Shift+ArrowRight', 'Shift+ArrowRight', 'Control+b');
  s = await app.state();
  check('bold keeps the selection', s.mode === 'across', s);
  check('and applies to both', /charlie\t\d+:0 \d+:1\n200\tS/.test(await app.saved()), await app.saved());

  await app.key('Backspace');
  s = await app.state();
  check('Backspace deletes it', /^Paragraph\|0\|alpha.*ection$/.test(s.blocks[1]), s.blocks);
});

const FAMILY = '👨‍👩‍👧';
const BYTES = Buffer.byteLength(FAMILY);

test('emoji', doc('T' + PLAIN, `p00\tab\t`, `p00\t${FAMILY}${FAMILY}c\t`), async (app, check) => {
  await app.key('End', 'Shift+ArrowRight', 'Shift+ArrowRight');
  let s = await app.state();
  check('Shift+Right across blocks takes an emoji whole', s.sel === `0:2 1:${BYTES}`, s.sel);

  await app.key('Shift+ArrowRight');
  s = await app.state();
  check('and the next', s.sel === `0:2 1:${2 * BYTES}`, s.sel);

  await app.key('Shift+ArrowLeft');
  s = await app.state();
  check('Shift+Left gives one back', s.sel === `0:2 1:${BYTES}`, s.sel);

  await app.key('Backspace');
  s = await app.state();
  check('and what is left is whole', s.blocks.join() === `Paragraph|0|ab${FAMILY}c`, s.blocks);
});

test('mouse', BASIC, async (app, check) => {
  const [x0, y0] = await app.at('alpha bravo', 0);
  await app.click('alpha bravo', 50);
  let s = await app.state();
  check('a click puts the caret there', /^1:[5-8] /.test(s.sel) && s.mode === 'text', s);

  await app.type('1');
  await app.page.mouse.click(x0 + 90, y0);
  await sleep(200);
  await app.type('2');
  s = await app.state();
  check('and again in the same block', /^Paragraph\|0\|.*1.*2/.test(s.blocks[1]), s);

  await app.key('Control+z', 'Control+z');
  await app.click('last words', 10, null, { clickCount: 2 });
  s = await app.state();
  check('a double-click selects a word', s.sel === '7:0 7:4', s.sel);
  check('and shows the toolbar', await app.has('toolbar', 'Formatting'));

  await app.shot('toolbar');
  await app.drag(await app.at('uno', 10), await app.at('task', 20), 'drag');
  s = await app.state();
  check('a drag selects across blocks', s.mode === 'across' && /^3:\d+ 6:\d+$/.test(s.sel), s);

  await app.shot('across');
  await app.click('Section', 5);
  await app.page.keyboard.down('Shift');
  await app.click('nested', 30);
  await app.page.keyboard.up('Shift');
  s = await app.state();
  check('Shift+click extends', s.mode === 'across' && /^2:\d+ 5:\d+$/.test(s.sel), s);

  const [x, y] = await app.at('last words');
  await app.page.mouse.click(x + 40, y + 120);
  await sleep(250);
  s = await app.state();
  check('a click below adds a paragraph', s.blocks.length === 9 && s.sel === '8:0 8:0', s);

  await app.page.mouse.click(...(await app.at('task', -14)));
  await sleep(200);
  check('the checkbox checks', (await app.saved()).includes('t01\ttask'));
});

test('blocks', BASIC, async (app, check) => {
  await app.key('Control+a', 'Control+a');
  let s = await app.state();
  check('Ctrl+A twice selects every block', s.mode === 'blocks 0 7', s);

  await app.key('Escape');
  s = await app.state();
  check('Escape returns to the text', s.mode === 'text', s);

  // A box drawn beside the text.
  const [x, y] = await app.at('alpha bravo', -30);
  const [, y2] = await app.at('uno');
  await app.drag([x - 60, y - 4], [x + 80, y2], 'box');
  s = await app.state();
  check('a box beside the text selects blocks', s.mode === 'blocks 1 3', s);

  await app.key('Shift+ArrowDown');
  s = await app.state();
  check('Shift+Down extends', s.mode === 'blocks 1 4', s);

  await app.key('ArrowDown');
  s = await app.state();
  check('Down moves', s.mode === 'blocks 5 5', s);

  await app.key('Control+Shift+ArrowUp');
  s = await app.state();
  check('Ctrl+Shift+Up moves the block', s.blocks[4].endsWith('nested') && s.mode === 'blocks 4 4', s);

  await app.key('Control+Shift+Digit1');
  s = await app.state();
  check('a shortcut changes its type', s.blocks[4].startsWith('H1'), s.blocks);

  await app.key('Backspace');
  s = await app.state();
  check('Backspace deletes it', s.blocks.length === 7 && !s.blocks.some(b => b.includes('nested')), s.blocks);
});

test('handles', BASIC, async (app, check) => {
  let [x, y] = await app.at('alpha bravo', 0);
  await app.page.mouse.move(x + 20, y);
  await sleep(350);
  await app.shot();
  await app.page.mouse.click(x - 14, y);
  await sleep(200);
  let s = await app.state();
  check('a click on the grip selects the block', s.mode === 'blocks 1 1', s);

  const [, end] = await app.at('last words', 0);
  await app.page.mouse.move(x + 20, y);
  await sleep(200);
  await app.drag([x - 14, y], [x + 40, end + 30], 'drag');
  s = await app.state();
  check('a drag moves it', s.blocks.at(-1).endsWith('charlie') && s.mode === 'blocks 7 7', s);

  await sleep(1200);
  [x, y] = await app.at('Section', 0);
  await app.page.mouse.move(x + 20, y);
  await sleep(250);
  await app.page.mouse.click(x - 33, y);
  await sleep(200);
  await app.type('new');
  s = await app.state();
  check('+ adds a block below', s.blocks[2] === 'Paragraph|0|new', s.blocks);

  await sleep(1200);
  [x, y] = await app.at('uno', -26);
  await app.page.mouse.move(x + 40, y);
  await sleep(250);
  await app.page.mouse.move(x - 14, y);
  await app.page.mouse.down();
  await app.page.mouse.move(x, y + 90, { steps: 4 });
  await app.key('Escape');
  await app.page.mouse.up();
  await sleep(150);
  const after = await app.state();
  check('Escape cancels a drag', after.blocks.join() === s.blocks.join(), after.blocks);
});

test('fades', BASIC, async (app, check) => {
  const { mouse } = app.page;
  const [x, y] = await app.at('alpha bravo', 0);
  /** Colours of a point beside the text, from before an action until after. */
  const colours = act => app.watch([x + 400, y], act);
  const steps = seen => new Set(seen).size;

  await mouse.move(x + 20, y);
  await sleep(350);
  const selecting = await colours(() => mouse.click(x - 14, y));
  check('the selection of a block fades in', steps(selecting) > 3, selecting);

  const clicking = await colours(() => mouse.click(x + 60, y));
  check('and out with a click', steps(clicking) > 3, clicking);

  await mouse.click(x - 14, y);
  await sleep(300);
  const onTitle = await app.at('Title', 100);
  const leaving = await colours(() => mouse.click(...onTitle));
  check('or one on the title', steps(leaving) > 3, leaving);

  const typing = await colours(() => app.key('ArrowDown', 'Enter'));
  check('text does not slide into place', steps(typing) === 1, typing);
});

test('toolbar', BASIC, async (app, check) => {
  await app.click('alpha bravo', 10, null, { clickCount: 2 });
  await app.click('Bold');
  await app.click('Strikethrough');
  check('buttons format, one after the other', /alpha bravo charlie\t5:9/.test(await app.saved()), await app.saved());

  await app.click('Color');
  await sleep(200);
  await app.shot('colors');
  await app.click('Red text', 16);
  check('a colour', /charlie\t5:9\.9\.0/.test(await app.saved()), await app.saved());

  await app.click('Color');
  check('is kept under Recently used', (await app.tree()).filter(l => l === 'button Red text').length === 2);

  await app.key('Escape');
  await app.click('Link');
  await sleep(150);
  check('Link asks for the address', (await app.focus()) === 'Link address', await app.focus());

  await app.shot('link');
  await app.type('example.com');
  await app.key('Enter');
  check('Enter applies it', /5:9\.9\.0:0.*\texample\.com/.test(await app.saved()), await app.saved());

  let s = await app.state();
  check('and returns to the text', s.mode === 'text' && s.sel === '1:5 1:5', s);

  await app.key('Control+k');
  await sleep(150);
  check('Ctrl+K in a link edits it', (await app.focus()) === 'Link address', await app.focus());

  await app.key('Escape');
  await app.type('!');
  s = await app.state();
  check('Escape leaves it as it was', s.blocks[1] === 'Paragraph|0|alpha! bravo charlie', s.blocks);
});

test(
  'link',
  doc('T' + PLAIN, 'p00\tstart\t', 'p00\tsee the link here\t8:0 4:0:0 5:0\thttps://example.com/page'),
  async (app, check) => {
    check('links are links', await app.has('link', 'link'));
    const at = await app.at('link', 10);
    await app.page.mouse.move(...at, { steps: 3 });
    await sleep(700);
    check('hovering shows the address', await app.has('button', 'Edit link'));
    await app.shot('hover');
    await app.click('Copy link');
    check('Copy link', (await app.clipboard()) === 'https://example.com/page', await app.clipboard());
    await app.click('Edit link');
    await app.key('Control+a');
    await app.type('b.org');
    await app.key('Enter');
    check('Edit link', (await app.saved()).endsWith('\tb.org'), await app.saved());
    await app.page.mouse.move(400, 700, { steps: 3 });
    await sleep(700);
    check('leaving hides it', !(await app.has('button', 'Edit link')));
    await app.click('start', 5);
    await app.page.mouse.move(...at, { steps: 3 });
    await sleep(700);
    await app.click('Remove link');
    check('Remove link', /see the link here\t$/.test(await app.saved()), await app.saved());
  },
);

test(
  'open',
  doc('T' + PLAIN, 'p00\tstart\t', 'p00\tsee the link here\t8:0 4:0:0 5:0\t' + url + 'other'),
  async (app, check) => {
    const opened = app.context.waitForEvent('page', { timeout: 4000 }).catch(() => null);
    await app.click('link', 10);
    const page = await opened;
    check('a click opens the link in a new tab', page?.url().endsWith('/other'), page?.url());
    app.errors.length = 0;
  },
);

test('clipboard', BASIC, async (app, check) => {
  await app.drag(await app.at('alpha bravo', 1), await app.at('two', 30));
  await app.key('Control+c');
  let text = await app.clipboard();
  check('copies Markdown', /charlie\n\n## Section\n\n- uno\n- two/.test(text), text);

  await app.key('Control+x');
  let s = await app.state();
  check('cuts', s.blocks.length === 5, s.blocks);

  await app.key('Control+v');
  s = await app.state();
  check('pastes blocks', s.blocks.includes('H2|0|Section') && s.blocks.includes('Bullet|0|two'), s.blocks);

  await app.click('last words', 10, null, { clickCount: 2 });
  await app.key('Control+c');
  text = await app.clipboard();
  check('copies inside a block', text === 'last', text);

  await app.key('End', 'Control+v');
  s = await app.state();
  check('and pastes into the line', s.blocks.at(-1).endsWith('last wordslast'), s.blocks);

  await app.key('Control+a', 'Control+a', 'Control+c');
  text = await app.clipboard();
  check('copies whole blocks', text.startsWith('start here') && text.trimEnd().endsWith('last wordslast'), text);
});

test(
  'code',
  doc(
    'T' + PLAIN,
    'p00\tstart\t',
    'c00rust\tfn main() { let a_long_name = "a line that is far wider than the page and so has to wrap or scroll sideways"; }\\nx\t',
    'p00\tend\t',
  ),
  async (app, check) => {
    await app.click('fn main', 20, 10);
    await app.key('Control+Home');
    await app.click('fn main', 20, 10);
    await app.key('Home', 'Tab');
    let s = await app.state();
    check('Tab indents code', s.blocks[1].startsWith('Code|0|  fn'), s.blocks);
    await app.page.mouse.move(...(await app.at('end', 5)));
    await app.click('Wrap lines');
    check('lines stop wrapping', (await app.saved()).includes('c01rust'));
    await app.shot('nowrap');
    await app.click('Copy code');
    check('Copy code', (await app.clipboard()).startsWith('  fn main'));
    await app.click('Language');
    await sleep(150);
    check('the language list opens', (await app.focus()) === 'Search languages', await app.focus());
    await app.shot('languages');
    await app.type('pyt');
    await app.key('Enter');
    check('and sets the language', (await app.saved()).includes('c01python'), await app.saved());
  },
);

test('math', doc('T' + PLAIN, 'p00\tstart\t', 'm00\te=mc^2\t', 'd00\t\t', 'p00\tend\t'), async (app, check) => {
  await app.key('End', 'ArrowDown');
  let s = await app.state();
  check('Down selects a formula as a block', s.mode === 'blocks 1 1', s);

  await app.key('ArrowDown');
  s = await app.state();
  check('then the divider', s.mode === 'blocks 2 2', s);

  await app.key('ArrowDown');
  s = await app.state();
  check('then goes on to the text', s.mode === 'text' && s.sel.startsWith('3:0'), s);

  await app.key('ArrowUp', 'ArrowUp', 'Enter');
  await sleep(200);
  check('Enter opens its TeX', (await app.focus()) === 'TeX', await app.focus());

  await app.type('+1');
  s = await app.state();
  check('typing changes the formula', s.blocks[1] === 'Math|0|e=mc^2+1', s.blocks);
  check('which is described', await app.has('image', 'Equation: e=mc^2+1'));

  await app.shot('edit');
  await app.type('\\frac{');
  check(
    'invalid TeX says why',
    (await app.tree()).filter(l => /StaticText/.test(l)).length > 0 && (await app.has('image', 'Equation: e=mc^2+1')),
  );

  await app.shot('invalid');
  await app.key('Escape');
  s = await app.state();
  check('Escape selects the block', s.mode === 'blocks 1 1', s);

  const editor = await app.box('Edit equation');
  check('the editor goes', await until(async () => !(await app.box('Edit equation'))), editor);

  await app.click('equation', 60);
  await sleep(200);
  check('a click opens it', (await app.focus()) === 'TeX', await app.focus());

  await app.key('Enter');
  await app.type('after');
  s = await app.state();
  check('Enter goes on below', s.blocks[2] === 'Paragraph|0|after', s.blocks);

  await app.key('Enter');
  await app.type('$$ ');
  s = await app.state();
  check('$$ and a space start one', s.blocks[3].startsWith('Math') && s.mode === 'math', s);
});

test(
  'structure',
  doc('T' + PLAIN, 'b00\tone\t', 'b10\tinner\t', 'b00\ttwo\t', 'm00\tx^2\t', 'p00\tafter\t', 'c00\tfoo\\nbar\t'),
  async (app, check) => {
    await app.key('Control+Shift+ArrowDown');
    let s = await app.state();
    check(
      'a block moves with what is nested in it',
      s.blocks.slice(0, 3).join() === 'Bullet|0|two,Bullet|0|one,Bullet|1|inner' && s.sel.startsWith('1:'),
      s,
    );
    await app.key('Tab');
    s = await app.state();
    check('and is nested with it', s.blocks.slice(1, 3).join() === 'Bullet|1|one,Bullet|2|inner', s.blocks);
    await app.key('Shift+Tab');
    s = await app.state();
    check('and back', s.blocks.slice(1, 3).join() === 'Bullet|0|one,Bullet|1|inner', s.blocks);
    await app.click('after', 5);
    await app.key('Home', 'Backspace');
    await sleep(200);
    s = await app.state();
    check(
      'Backspace after a formula goes to it, and leaves both as they are',
      s.blocks[3] === 'Math|0|x^2' && s.blocks[4] === 'Paragraph|0|after' && s.mode === 'math',
      s,
    );
    await app.key('Escape');
    await app.click('foo', 5, 10);
    await app.key('Control+a', 'Tab');
    s = await app.state();
    check('Tab indents the selected lines of code', s.blocks[5] === 'Code|0|  foo\n  bar', s.blocks);
    await app.key('Shift+Tab');
    s = await app.state();
    check('Shift+Tab takes that back', s.blocks[5] === 'Code|0|foo\nbar', s.blocks);
  },
);

const NEWER = 'notely 9\nsaved by a later version';
test('unreadable', NEWER, async (app, check) => {
  check('the log says so', app.errors.length === 1 && app.errors[0].includes('could not read'), app.errors);

  app.errors.length = 0;
  await app.type('x');
  check('the document is saved', (await app.saved()).startsWith('notely 2'), await app.saved());

  const kept = await app.page.evaluate(() => localStorage.getItem('notely:unreadable.notely'));
  check('and the one that could not be read is kept', kept === NEWER, kept);
});

test('pages', BASIC, async (app, check) => {
  const { page } = app;
  const address = () => new URL(page.url()).hash.slice(1);
  const stored = id => page.evaluate(id => localStorage.getItem(`notely:page-${id}.notely`), id);
  const titled = title => until(async () => (await app.state()).title === title, 3);

  await app.key('End', 'Enter');
  await app.type('/page');
  await app.shot('menu');
  await app.key('Enter');
  let s = await app.state();
  check('/page opens a new page', s.title === '' && s.blocks.join() === 'Paragraph|0|', s);
  check('with the keyboard in its title', (await app.focus()) === 'Page title', await app.focus());
  const child = address();
  check('at an address of its own', /^[0-9a-f]+$/.test(child), page.url());

  await app.type('Child');
  await app.key('Enter');
  await app.type('inside');
  await app.saved();
  check('it is saved by itself', (await stored(child))?.includes('Child\t\t\np00\tinside'), await stored(child));
  check('and is the name of the tab', (await page.title()) === 'Child – Notely', await page.title());
  check('it says where it is', await app.has('link', 'Title'));

  await app.shot('child');
  await app.click('Title', 10);
  check('the way back leads there', await titled('Title'));
  s = await app.state();
  check('where the page is a block', s.blocks[1].startsWith('Page(') && s.blocks.length === 9, s.blocks);
  check('called by its title', await app.has('link', 'Child, page'));

  await app.shot('parent');
  await page.goBack();
  check('Back goes to the page before', await titled('Child'));

  await page.goForward();
  check('and Forward on again', await titled('Title'));

  await app.click('Child, page', 20);
  check('a click on it opens it', (await titled('Child')) && address() === child, page.url());

  await app.key('Control+z');
  s = await app.state();
  check('with what can be undone', s.blocks.join() === 'Paragraph|0|', s.blocks);

  await app.key('Control+Shift+z', 'End', 'Enter');
  await app.type('/page');
  await app.key('Enter');
  await app.type('Grandchild');
  await app.saved();
  await page.reload();
  await app.started();
  check('reloading stays on the page', await titled('Grandchild'));
  const path = (await app.tree()).filter(line => /^link (Title|Child)/.test(line));
  check('and knows the way to it', path.length === 2, path);

  await app.shot('grandchild');
  await app.key('ArrowDown', 'Alt+ArrowLeft');
  check('Alt+Left goes back', await titled('Child'));

  await app.key('Control+Home', 'ArrowDown');
  s = await app.state();
  check('arrows select the block of a page', s.mode === 'blocks 1 1', s);

  await app.key('Control+c');
  const copied = await app.clipboard();
  check('it is copied as a link', /^\[Grandchild\]\(notely:[0-9a-f]+\)$/.test(copied), copied);

  await app.key('Enter');
  check('Enter opens it', await titled('Grandchild'));
});

test('subpage', TALL.replace('p00\tline 60.\t', 'g00a1\t\t'), async (app, check) => {
  const { page } = app;
  await page.evaluate(() => localStorage.setItem('notely:page-a1.notely', 'notely 2\nSub\t🌵\t\np00\tinside\t'));
  await page.reload();
  await app.started();
  const top = async () => Math.round((await app.box('Sub, page'))[1]);

  await page.mouse.move(500, 400);
  await page.mouse.wheel(0, 1700);
  await sleep(500);
  const before = await top();
  await app.click('Sub, page', 20);
  await until(() => app.box('Page icon'));
  check('a page opens at its top', (await app.box('Page icon'))[1] > 0, await app.box('Page icon'));

  await page.goBack();
  await until(() => app.box('Sub, page'));
  await sleep(200);
  check('and the one before where it was left', (await top()) === before, [before, await top()]);

  await app.click('line 61.', 5);
  await app.key('Home', 'Backspace');
  let s = await app.state();
  check('Backspace beside a page selects it', s.mode === 'blocks 60 60' && s.blocks.length === 80, s);

  await app.key('Backspace');
  s = await app.state();
  const kept = await page.evaluate(() => localStorage.getItem('notely:page-a1.notely'));
  check('and once more deletes it, but not what is in it', s.blocks.length === 79 && kept.includes('inside'), kept);

  await app.key('Control+z');
  check('so that it can be undone', await app.has('link', 'Sub, page'));
});

test('missing', BASIC, async (app, check) => {
  await app.page.goto(`${url}#abc`);
  await app.page.reload();
  await app.started();
  const { title } = await app.state();
  check('an address of no page opens the first one', title === 'Title', title);
});

test('page', doc('Title' + PLAIN, 'p00\tstart\t'), async (app, check) => {
  await app.click('Add cover');
  await sleep(1200);
  await app.click('Add icon');
  let saved = await app.saved();
  check('adds a cover and an icon', /^notely 2\nTitle\t[^\t]+\t[a-z]+\n/.test(saved), saved);

  await app.page.mouse.move(600, 100);
  await sleep(250);
  await app.click('Change cover');
  await app.shot('covers');
  await app.click('mint cover', 30);
  await app.key('Escape');
  check('Change cover', /\tmint\n/.test(await app.saved()));

  await app.click('Page icon', 30);
  await sleep(400);
  check('the icon opens the picker', (await app.focus()) === 'Filter emoji', await app.focus());

  await app.shot('emoji');
  await app.type('rocket');
  await sleep(200);
  await app.shot('filter');
  await app.key('Enter');
  check('Enter takes the first match', /Title\t\S*🚀/.test(await app.saved()), await app.saved());

  await app.click('Page icon', 30);
  await sleep(300);
  await app.click('Flags', 10);
  await sleep(300);
  await app.shot('flags');
  check('a category button goes there', await app.has('button', 'flag: '));

  await app.click('Remove icon');
  check('Remove', /Title\t\t/.test(await app.saved()), await app.saved());

  await app.page.mouse.click(300, 60);
  await sleep(200);
  await app.type('x');
  check(
    'a press on the cover leaves the keyboard in the text',
    (await app.state()).blocks[0].includes('x'),
    await app.state(),
  );

  await app.page.mouse.move(600, 100);
  await sleep(200);
  await app.click('Remove');
  check('and the cover', /Title\t\t\n/.test(await app.saved()), await app.saved());
});

test('ime', BASIC, async (app, check) => {
  await app.key('End');
  await app.cdp.send('Input.imeSetComposition', { text: 'にほ', selectionStart: 2, selectionEnd: 2 });
  await sleep(150);
  let s = await app.state();
  check('a composition is not in the document yet', s.blocks[0] === 'Paragraph|0|start here', s.blocks);

  await app.shot();
  await app.cdp.send('Input.insertText', { text: '日本' });
  await sleep(250);
  s = await app.state();
  check('what is composed is', s.blocks[0] === 'Paragraph|0|start here日本', s.blocks);

  await app.key('Shift+ArrowDown');
  await app.cdp.send('Input.insertText', { text: '語' });
  await sleep(300);
  s = await app.state();
  check(
    'and replaces a selection across blocks',
    s.blocks[0].startsWith('Paragraph|0|start here日本語') && s.blocks.length === 7,
    s.blocks,
  );
});

test('tree', BASIC, async (app, check) => {
  const t = await app.tree();
  const has = (...l) => l.every(l => t.some(x => x.startsWith(l)));
  check(
    'title, headings, lists and to-dos are what they are',
    has('heading Title', 'heading Section', 'list', 'listitem', 'checkbox Done', 'main Document'),
    t,
  );
  check(
    'the text being edited is in a field',
    has('textbox Text = start here'),
    t.filter(l => /textbox/.test(l)),
  );
  check(
    'no block is a button',
    !t.some(l => /^button .*(alpha|uno|last)/.test(l)),
    t.filter(l => /button/.test(l)),
  );

  await app.key('ArrowDown', 'ArrowDown');
  check('a new block is read out', /Section/.test(await app.said()), await app.said());
  check('a heading stays one while edited', await app.has('heading Section'));
});

test(
  'touch',
  doc('T' + PLAIN, ...Array.from({ length: 40 }, (_, i) => `p00\tline ${i} of many\t`)),
  async (app, check) => {
    await app.page.touchscreen.tap(...(await app.at('line 3 of', 30)));
    await sleep(400);
    let s = await app.state();
    check('a tap puts the caret there', /^3:[1-9]/.test(s.sel), s.sel);
    await app.type('Q');
    s = await app.state();
    check('and typing goes there', s.blocks[3].includes('Q'), s.blocks[3]);
    const { sel } = s;
    const touch = (type, y) =>
      app.cdp.send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchEnd' ? [] : [{ x: 200, y }] });
    const [, y] = await app.at('line 9 of');
    await touch('touchStart', y);
    for (let i = 1; i <= 10; i++) {
      await touch('touchMove', y - i * 25);
      await sleep(16);
    }
    await touch('touchEnd');
    await sleep(1500);
    s = await app.state();
    check('a swipe scrolls and leaves the caret', s.sel === sel && (await app.at('line 9 of'))[1] < y - 100, [
      sel,
      s.sel,
    ]);

    /** Whether the page moves while a finger that is held down pulls it. */
    const moves = async by => {
      // Rune tells no positions past the end, so it compares pictures: of the
      // text alone, without the caret, which blinks, and the scroll bar.
      const picture = () => app.page.screenshot({ clip: { x: 60, y: 250, width: 200, height: 120 } });
      const before = await picture();
      await touch('touchStart', 400);
      for (let i = 1; i <= 10; i++) {
        await touch('touchMove', 400 + (by * i) / 10);
        await sleep(16);
      }
      await sleep(200);
      const during = await picture();
      await touch('touchEnd');
      await sleep(600);
      return !before.equals(during);
    };
    // To the first line, and past it to the title.
    await app.key('Control+Home');
    for (let i = 0; i < 2; i++) await moves(350);
    check('the page does not bounce at its top', !(await moves(300)));

    for (let i = 0; i < 6; i++) await moves(-350);
    check('nor at its end', !(await moves(-350)));
  },
  { viewport: { width: 412, height: 800 }, hasTouch: true, isMobile: true },
);

test('loading', null, async (app, check) => {
  const { page } = app;
  const cacheNames = () => page.evaluate(() => caches.keys());
  const opened = () => page.evaluate(() => document.documentElement.dataset.version ?? 'first');
  const connection = megabits =>
    app.cdp.send('Network.emulateNetworkConditions', {
      offline: false,
      latency: 0,
      downloadThroughput: megabits < Infinity ? megabits * 125_000 : -1,
      uploadThroughput: -1,
    });

  // The first visit, over a slow connection.
  await connection(100);
  const firstVisit = app.goto(savingUrl);
  const isHalfDone = async () => {
    const progress = await page.getAttribute('#bar', 'aria-valuenow', { timeout: 100 }).catch(() => null);
    return progress > 25 && progress < 90;
  };
  check('a slow download shows how far it is', await until(isHalfDone));

  const note = await page.textContent('#note');
  check('and what it is', /^Downloading the app, \d+ MB\. After this it opens at once\.$/.test(note), note);

  await app.shot();
  await firstVisit;
  check('then gives way to the app', (await page.$('#loading')) === null);

  await connection(Infinity);

  const isSaved = () =>
    page.evaluate(async () => {
      const registration = await navigator.serviceWorker.getRegistration();
      return registration?.active?.state === 'activated';
    });
  check('the app is saved', await until(isSaved), await cacheNames());
  check('without a second download', savingSite.sent['/pkg/notely_bg.wasm'] === 1, savingSite.sent);

  await app.type('typed');
  await app.saved();
  savingSite.isDown = true;
  await app.goto(savingUrl);
  const { blocks } = await app.state();
  check('it opens without a connection', blocks[0].includes('typed'), blocks);

  savingSite.isDown = false;

  // A new version, while only some of its files are published.
  const saved = await cacheNames();
  const sentBefore = savingSite.sent['/index.html'];
  savingSite.changed = { ...newVersion('second'), '/index.html': 'not of this version' };
  await app.goto(savingUrl);
  const isTried = () => savingSite.sent['/index.html'] > sentBefore;
  const isGivenUp = () =>
    page.evaluate(async () => {
      const { installing, waiting } = await navigator.serviceWorker.getRegistration();
      return !installing && !waiting;
    });
  const isRefused = (await until(isTried)) && (await until(isGivenUp));
  const namesAfter = await cacheNames();
  check('a version that is not complete is not saved', isRefused && `${namesAfter}` === `${saved}`, namesAfter);

  savingSite.changed = newVersion('third');
  await app.goto(savingUrl);
  check('a new version does not hold up opening', (await opened()) === 'first', await opened());

  const isReplaced = async () => `${await cacheNames()}` === 'notely-third' && (await isSaved());
  check('and is saved meanwhile, in place of the old one', await until(isReplaced), await cacheNames());

  await app.goto(savingUrl);
  check('to open the next time', (await opened()) === 'third', await opened());

  // The browser's own, about the server that was down.
  app.errors.length = 0;
});

/** The files that differ in a new version of the app. */
function newVersion(version) {
  const read = name => fs.readFileSync(path.join(root, name), 'utf8');
  const index = read('index.html').replace('<html', `<html data-version="${version}"`);
  const build = JSON.parse(read('pkg/build.js').replace('self.BUILD = ', '').replace(/;\s*$/, ''));
  build.version = version;
  build.files[''] = sha256(index);
  return { '/index.html': index, '/pkg/build.js': `self.BUILD = ${JSON.stringify(build)};` };
}

test('failing', null, async (app, check) => {
  const { page } = app;
  await page.route('**/*.wasm*', route => route.fulfill({ status: 503 }));
  await page.goto(url);
  await page.waitForSelector('#retry:visible');
  const note = await page.textContent('#note');
  check('a failed download is explained', note.includes('could not start') && note.includes('503'), note);

  await app.shot();

  await page.unroute('**/*.wasm*');
  await page.click('#retry');
  await app.started();
  check('and can be tried again', true);

  app.errors.length = 0;
});

test('reveal', TALL, async (app, check) => {
  /** Whether a line comes to be inside the window, which is 800 points high. */
  const comesInView = line =>
    until(async () => {
      const [, y, , height] = await app.box(`line ${line}.`);
      return y >= 0 && y + height <= 800;
    }, 2);

  for (let i = 0; i < 30; i++) await app.page.keyboard.press('ArrowDown');
  await sleep(200);
  check('the page follows the caret down', (await app.state()).sel === '30:0 30:0' && (await comesInView(29)));

  await app.key('Control+End');
  check('to the end', await comesInView(78));

  await app.key('Control+Home');
  check('and back', await comesInView(1));

  await app.key('Control+a', 'Control+a');
  check('it follows a selection of blocks', await comesInView(78));

  await app.key('Escape');
  await sleep(300);
  check('and stays as that ends', await comesInView(78));
});

/** 3000 blocks: a heading, then 24 paragraphs of two lines, and so on. */
const LONG = Array.from({ length: 3000 }, (_, i) => {
  if (i % 25 === 0) return `200\tPart ${i / 25}\t`;
  const sentence = 'with a sentence of ordinary length, so that it wraps on to a second line of the page every time.';
  return `p00\tParagraph ${i} ${sentence}\t`;
});

test('long', doc('Long' + PLAIN, ...LONG), async (app, check, note) => {
  const twoFrames = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  const time = async (what, act, most) => {
    const times = 12;
    const start = Date.now();
    for (let i = 0; i < times; i++) {
      await act();
      await app.page.evaluate(twoFrames);
    }
    const ms = (Date.now() - start) / times;
    note(`${what}: ${ms.toFixed(0)} ms`);
    check(`${what} takes under ${most} ms in 3000 blocks`, ms < most, ms);
  };
  await time('a letter', () => app.page.keyboard.press('x'), 150);
  await time('a new block', () => app.page.keyboard.press('Enter'), 200);
  await time('scrolling', () => app.page.mouse.wheel(0, 300), 150);
});

/** Runs a test and gives its results: whether each check passed, and its text. */
async function runTest(browser, { name, document, run, options }) {
  const results = [];
  const check = (what, passed, saw) => {
    const details = passed || saw === undefined ? '' : `\n         saw ${JSON.stringify(saw).slice(0, 700)}`;
    results.push({ passed: Boolean(passed), text: what + details });
  };
  const note = text => results.push({ text });
  const timeout = sleep(45000).then(() => {
    throw new Error('took too long');
  });

  let app;
  try {
    app = await App.open(browser, url, { name, document, options });
    await Promise.race([run(app, check, note), timeout]);
  } catch (error) {
    check(`stopped: ${error.message.split('\n')[0]}`, false);
  }
  if (app?.errors.length) {
    check('no errors in the console', false, app.errors);
  }
  await app?.close();
  return results;
}

function print(name, results) {
  console.log(name);
  for (const { passed, text } of results) {
    const mark = passed === undefined ? '    ' : passed ? 'ok  ' : 'FAIL';
    console.log(`  ${mark} ${text}`);
  }
}

async function runInTurn(queue, results) {
  const browser = await launchBrowser(new URL(savingUrl).origin);
  for (let next; (next = queue.shift());) {
    results.set(next.name, await runTest(browser, next));
  }
  await browser.close();
}

const chosen = tests.filter(({ name }) => name.includes(only));
const results = new Map();
// The one that measures time runs alone.
const queue = chosen.filter(({ name }) => name !== 'long');
const workers = Math.min(queue.length, WORKERS);
await Promise.all(Array.from({ length: workers }, () => runInTurn(queue, results)));
await runInTurn(
  chosen.filter(({ name }) => name === 'long'),
  results,
);

site.stop();
savingSite.stop();

for (const { name } of chosen) print(name, results.get(name));
const failed = [...results.values()].flat().filter(({ passed }) => passed === false).length;
console.log(failed ? `${failed} failed` : 'all passed');
process.exit(failed ? 1 : 0);

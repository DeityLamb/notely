// Editing a page: with the keyboard, the mouse and a finger.
import { sleep, until } from './harness.mjs';
import { BASIC, doc, PLAIN, TALL, test, url } from './suite.mjs';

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

  await app.key('Backspace', 'Backspace', 'Backspace');
  check('it is back when what matches nothing is deleted', await app.has('listbox', 'Block types'));
  await app.key('Backspace');
  check('and gone with the slash', !(await app.has('listbox')));
  await app.type('/zzz');
  await app.key('Enter');
  s = await app.state();
  check(
    'Enter without a match is a new line',
    s.blocks[3] === 'Todo|0|a/b /zzz' && s.blocks[4] === 'Todo|0|',
    s.blocks,
  );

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
  check('+ opens the menu', await app.has('listbox', 'Block types'));
  await app.shot('plus');
  await app.type('quo');
  await app.key('Enter');
  await app.type('new');
  s = await app.state();
  check('for a block it adds below', s.blocks[2] === 'Quote|0|new', s.blocks);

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

test('grabbing', BASIC, async (app, check) => {
  /** Selects blocks 1 to 3 with a box drawn beside them. */
  const box = async () => {
    const [x, y] = await app.at('alpha bravo', -30);
    const [, y2] = await app.at('uno');
    await app.drag([x - 60, y - 4], [x + 80, y2]);
  };
  const before = (await app.state()).blocks;
  await box();
  await app.click('alpha bravo', 40);
  let s = await app.state();
  check('a click on selected blocks goes into the text', s.mode === 'text' && s.sel.startsWith('1:'), s);

  await app.click('start here');
  await box();
  const [x, y] = await app.at('alpha bravo', 60);
  const [, end] = await app.at('last words', 0);
  await app.drag([x, y], [x + 30, end + 30], 'blocks');
  s = await app.state();
  const moved = [before[0], ...before.slice(4), ...before.slice(1, 4)];
  check('any of them moves them all', s.blocks.join() === moved.join() && s.mode === 'blocks 5 7', s);

  // Text selected in several blocks is grabbed too.
  await sleep(1200);
  await app.click('start here');
  const from = await app.at('alpha bravo', 30);
  const to = await app.at('uno', 10);
  await app.drag(from, to);
  check('text is selected in several', (await app.state()).mode === 'across', await app.state());
  const [tx, ty] = await app.at('Title', 60);
  await app.drag(await app.at('alpha bravo', 50), [tx, ty - 20], 'text');
  s = await app.state();
  check('and they are moved by it', s.blocks[0] === before[1] && s.mode.startsWith('blocks 0'), s);

  await app.key('Control+a', 'Control+a');
  await app.page.mouse.move(...(await app.at('alpha bravo', 50)));
  await app.page.mouse.down();
  await app.page.mouse.move(x, y + 90, { steps: 4 });
  await app.key('Escape');
  await app.page.mouse.up();
  check('Escape cancels it', (await app.state()).blocks.join() === s.blocks.join(), await app.state());
});

test('fades', BASIC, async (app, check) => {
  const { mouse } = app.page;
  const [x, y] = await app.at('alpha bravo', 0);
  /** Colours of a point beside the text, from before an action until after. */
  const colours = async act => (await app.watch([[x + 400, y]], act)).flat();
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

  // Until it is where the pasted blocks have moved it.
  await sleep(500);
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

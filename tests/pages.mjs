// Pages: their title, icon and cover, pages inside pages, and the peek.
import { sleep, until } from './harness.mjs';
import { BASIC, doc, PLAIN, TALL, test, url } from './suite.mjs';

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

const NEWER = 'notely 9\nsaved by a later version';

test('unreadable', NEWER, async (app, check) => {
  check('the log says so', app.errors.length === 1 && app.errors[0].includes('could not read'), app.errors);

  app.errors.length = 0;
  await app.type('x');
  check('the document is saved', (await app.saved()).startsWith('notely 2'), await app.saved());

  const kept = await app.page.evaluate(() => localStorage.getItem('notely:unreadable.notely'));
  check('and the one that could not be read is kept', kept === NEWER, kept);
});

test('missing', BASIC, async (app, check) => {
  await app.page.goto(`${url}#abc`);
  await app.page.reload();
  await app.started();
  const { title } = await app.state();
  check('an address of no page opens the first one', title === 'Title', title);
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

/** A page that leads to another one, which leads to a third. */
const NESTED = {
  'notely:doc': doc('Outside' + PLAIN, 'p00\tbefore\t', 'g00a1\t\t', 't00\ttask\t', 'p00\tafter\t'),
  'notely:page-a1.notely': doc('Inside\t🌵\t', 'p00\tinner text\t', 'g00a2\t\t', 'p00\tinner end\t'),
  'notely:page-a2.notely': doc('Deepest' + PLAIN, 'p00\tat the bottom\t'),
};

test(
  'peek',
  null,
  async (app, check) => {
    const { page } = app;
    const peeked = async () => (await app.state()).peek;
    const isPeeking = async title => {
      const isSo = await until(async () => ((await peeked())?.title ?? null) === title, 3);
      await sleep(200);
      return isSo;
    };
    const altClick = async (text, dx) => {
      await page.keyboard.down('Alt');
      await app.click(text, dx);
      await page.keyboard.up('Alt');
    };
    const widthOf = async label => (await app.box(label))?.[2];
    await app.store(NESTED);

    const before = await app.box('task');
    await altClick('Inside, page', 30);
    check('Alt+click opens a page over this one', await isPeeking('Inside'), await app.state());
    let s = await app.state();
    check('which stays open', s.title === 'Outside' && !page.url().includes('#'), [s.title, page.url()]);
    await sleep(300);
    const after = await app.box('task');
    check('exactly where it was', `${after}` === `${before}`, [before, after]);
    await app.shot('side');

    await page.mouse.click(1200, 20);
    s = await app.state();
    check('a click on nothing in it does not go through', s.mode === 'none', s.mode);

    // Its icon goes over places right of it, where nothing else is.
    const [x, y] = await app.at('Page icon', 39);
    const places = Array.from({ length: 16 }, (_, i) => [x + 80 + 30 * i, y]);
    const closing = await app.watch(places, () => app.key('Escape'));
    const passed = places.filter((_, i) => closing.some(colours => colours[i] !== closing[0][i])).length;
    check('it slides away as it closes', (await isPeeking(null)) && passed > 5, passed);
    await altClick('Inside, page', 30);
    await isPeeking('Inside');

    await app.click('inner end', 10);
    await app.key('End');
    await app.type(' more');
    s = await app.state();
    check('it can be edited', s.peek.blocks[2] === 'Paragraph|0|inner end more' && s.mode !== 'text', s);
    await app.click('after', 10);
    await app.key('End');
    await app.type(' too');
    s = await app.state();
    check('and so can the page beside it', s.blocks[3] === 'Paragraph|0|after too' && s.peek.mode !== 'text', s);
    await app.key('Control+z');
    s = await app.state();
    check('each with its own undo', s.blocks[3] === 'Paragraph|0|after' && s.peek.blocks[2].endsWith('more'), s);
    await app.saved();
    const stored = await page.evaluate(() => localStorage.getItem('notely:page-a1.notely'));
    check('both are saved', stored.includes('inner end more'), stored);

    await app.key('Escape');
    check('Esc closes it, from the page beside it', await isPeeking(null));
    await app.type('!');
    s = await app.state();
    check('and leaves the keyboard in the page', s.blocks[3].endsWith('after!'), s.blocks);

    await altClick('Inside, page', 30);
    await isPeeking('Inside');
    await app.key('Escape');
    check('and from within', await isPeeking(null));

    await altClick('Inside, page', 30);
    await isPeeking('Inside');
    await altClick('Deepest, page', 30);
    check('Alt+click on a page in it opens that in its place', await isPeeking('Deepest'), await peeked());
    await app.key('Alt+ArrowLeft');
    check('Alt+Left goes back in it', await isPeeking('Inside'), await peeked());

    await app.key('Control+Enter');
    s = await app.state();
    check('Ctrl+Enter opens it in full', s.title === 'Inside' && s.peek === null && page.url().endsWith('#a1'), s);
    check('with what was typed', s.blocks[2].endsWith('more'), s.blocks);
    await page.goBack();
    check('and Back returns', await until(async () => (await app.state()).title === 'Outside'));

    await altClick('Inside, page', 30);
    await isPeeking('Inside');
    await app.click('Deepest, page', 30);
    s = await app.state();
    check('a click on a page in it opens that in full', s.title === 'Deepest' && s.peek === null, s);
    const way = (await app.tree()).filter(l => /^link/.test(l)).join();
    check('which is in both', /Outside.*Inside/.test(way), way);
    await page.goBack();
    await until(async () => (await app.state()).title === 'Outside');

    await altClick('Inside, page', 30);
    await isPeeking('Inside');
    await altClick('Inside, page', 30);
    await app.click('inner end more', 10);
    await app.key('Control+z');
    s = await app.state();
    check('opening it again changes nothing', s.peek.blocks[2] === 'Paragraph|0|inner end', s.peek);

    await app.key('Control+Shift+z');
    await app.click('Close', 10);
    check('Close closes it', await isPeeking(null));

    await altClick('Inside, page', 30);
    await isPeeking('Inside');
    // Places its left edge goes over. Those not under it are darker.
    const edgeWay = Array.from({ length: 10 }, (_, i) => [300 + 40 * i, 500]);
    const isDark = colour => !colour.startsWith('255,255,255');
    const entering = await app.watch(edgeWay, () => app.click('Center peek', 10));
    const covered = new Set(edgeWay.map((_, i) => entering.findLastIndex(colours => isDark(colours[i]))));
    check('it moves to the middle', covered.size > 3, [...covered]);
    check(
      'one is in the middle',
      (await peeked())?.title === 'Inside' && (await widthOf('Inside, peek')) === 860,
      await app.box('Inside, peek'),
    );
    await app.shot('center');
    const leaving = await app.watch(edgeWay, () => app.click('Side peek', 10));
    const left = new Set(edgeWay.map((_, i) => leaving.findIndex(colours => isDark(colours[i]))));
    check('and back to the side', left.size > 3 && (await widthOf('Inside, peek')) === 700, [...left]);
    await app.click('Center peek', 10);
    await sleep(300);
    await app.click('inner text', 10);
    await app.key('End');
    await app.type('Z');
    s = await app.state();
    check(
      'which can be clicked into and edited',
      s.peek.blocks[0].endsWith('textZ') && !s.blocks.join().includes('Z'),
      s,
    );
    await page.mouse.click(10, 400);
    check('a click around it closes it', await isPeeking(null));

    await page.reload();
    await app.started();
    await app.key('Control+Home', 'ArrowDown', 'Alt+Enter');
    check('Alt+Enter opens the selected page', await isPeeking('Inside'), await app.state());
    await sleep(300);
    check('in the way chosen last', (await widthOf('Inside, peek')) === 860, await app.box('Inside, peek'));

    check('without a Close button', !(await app.has('button', 'Close')));
    await app.key('Escape');
    check('Esc closes it there too', await isPeeking(null));
    await altClick('Inside, page', 30);
    await isPeeking('Inside');
    await app.click('Open in full page', 10);
    check('and the button beside it opens it in full', await until(async () => (await app.state()).title === 'Inside'));
  },
  { viewport: { width: 1400, height: 800 } },
);

test(
  'peek-phone',
  null,
  async (app, check) => {
    await app.store(NESTED);
    await app.key('Control+Home', 'ArrowDown', 'Alt+Enter');
    await sleep(400);
    const box = await app.box('Inside, peek');
    check('in a narrow window it covers the page', box?.[0] === 0 && box[2] === 420, box);
    check('and can be closed there', await app.has('button', 'Close'));
    check('but not moved', !(await app.has('button', 'Center peek')));
    await app.shot();
  },
  { viewport: { width: 420, height: 800 } },
);

test('browser-tabs', null, async (app, check) => {
  const { page, context } = app;
  await app.store(NESTED);
  /** Does something that opens a tab, and gives the title of its page. */
  const opened = async act => {
    const [tab] = await Promise.all([context.waitForEvent('page', { timeout: 5000 }), act()]);
    await tab.waitForFunction(() => window.__notely, null, { timeout: 20000 });
    await sleep(300);
    return tab;
  };
  const titleOf = tab => tab.evaluate(() => window.__notely.title);
  const ctrlClick = async (text, dx) => {
    await page.keyboard.down('Control');
    await app.click(text, dx);
    await page.keyboard.up('Control');
  };

  /** Goes to another window and back, as far as the page can tell. */
  const comeBack = async () => {
    for (const type of ['blur', 'focus']) {
      await page.evaluate(type => {
        document.hasFocus = () => type === 'focus';
        window.dispatchEvent(new Event(type));
      }, type);
      await sleep(200);
    }
  };

  const tab = await opened(() => ctrlClick('Inside, page', 30));
  check('Ctrl+click opens a page in a tab', (await titleOf(tab)) === 'Inside' && tab.url().endsWith('#a1'), tab.url());
  check('and leaves this one as it was', (await app.state()).title === 'Outside');

  // What the other tab changes is here when this one is gone back to.
  await page.bringToFront();
  await app.click('Inside, page', 30);
  await page.goBack();
  await until(async () => (await app.state()).title === 'Outside');
  const change = text =>
    tab.evaluate(([key, text]) => localStorage.setItem(key, text), ['notely:page-a1.notely', text]);
  await change(NESTED['notely:page-a1.notely'].replace('Inside', 'Changed').replace('inner text', 'other text'));
  await comeBack();
  await app.click(', page', 30);
  let s = await app.state();
  check('a page changed in another tab is read again', s.title === 'Changed' && s.blocks[0].endsWith('other text'), s);

  await change(NESTED['notely:page-a1.notely'].replace('inner text', 'once more'));
  await comeBack();
  s = await app.state();
  check('also while it is shown', s.title === 'Inside' && s.blocks[0].endsWith('once more'), s);
  await app.type('X');
  await app.saved();
  const saved = await page.evaluate(() => localStorage.getItem('notely:page-a1.notely'));
  check('and nothing of it is lost by typing on', saved.includes('once more') && saved.includes('X'), saved);

  await page.goBack();
  await until(async () => (await app.state()).title === 'Outside');
  await page.keyboard.down('Alt');
  await app.click('Inside, page', 30);
  await page.keyboard.up('Alt');
  await sleep(300);
  const full = await opened(() => ctrlClick('Open in full page', 10));
  check('so does Ctrl+click on the button of the peek', (await titleOf(full)) === 'Inside');

  await page.bringToFront();
  await app.key('Escape');
  await app.click('Inside, page', 30);
  await app.key('Alt+ArrowLeft');
  check('Alt+Left goes back', await until(async () => (await app.state()).title === 'Outside', 3));
  await app.key('Alt+ArrowRight');
  check('Alt+Right forward again', await until(async () => (await app.state()).title === 'Inside', 3));
});

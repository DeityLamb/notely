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
    /** What each bar with the way to a page says. */
    const ways = () =>
      page.evaluate(() =>
        [...document.querySelectorAll('[data-rune-a11y] [aria-label="Path"]')].map(way => way.textContent.trim()),
      );
    check('its bar does not repeat its title', (await ways()).join() === 'Outside', await ways());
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
    check('and its bar has the way back', (await ways()).sort().join() === 'Inside,Outside', await ways());
    await app.shot('deeper');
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
  await app.key('Control+Backslash');
  await opened(async () => {
    await page.keyboard.down('Control');
    await new Sidebar(app).click('Inside');
    await page.keyboard.up('Control');
  });
  await sleep(500);
  check('one for each click, also in the sidebar', context.pages().length === 3, context.pages().length);
  await app.key('Control+Backslash');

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

test('path', TALL, async (app, check) => {
  const bar = () =>
    app.page.evaluate(() => {
      const path = document.querySelector('[data-rune-a11y] [aria-label="Path"]');
      return { text: path?.textContent, top: path?.getBoundingClientRect().top };
    });
  const before = await bar();
  check('the first page has a path too', before.text.includes('Tall') && before.top === 0, before);
  await app.page.mouse.move(500, 500);
  await app.page.mouse.wheel(0, 900);
  await sleep(500);
  const after = await bar();
  check('which stays when it is scrolled', after.top === 0 && after.text.includes('Tall'), after);
});

/** A page with a word far down in it. */
const LONG = doc(
  'Long\t\tocean',
  ...Array.from({ length: 80 }, (_, i) => (i === 70 ? 'p00\tthe needle\t' : `p00\tline ${i}.\t`)),
);

/** The sidebar, as tests use it. */
class Sidebar {
  constructor(app) {
    this.app = app;
  }

  /**
   * The titles of the pages in a group, each after a dot for every page it is
   * in.
   */
  lines(group = 'Pages') {
    return this.app.page.evaluate(group => {
      const tree = document.querySelector(`[data-rune-a11y] [role="tree"][aria-label="${group}"]`);
      const lines = [...(tree?.querySelectorAll('[role="treeitem"]') ?? [])];
      return lines.map(line => '.'.repeat(line.ariaLevel - 1) + line.textContent.trim()).join(' ');
    }, group);
  }

  async lists(lines, group) {
    const isSo = await until(async () => (await this.lines(group)) === lines, 2);
    await sleep(300);
    return isSo;
  }

  /** A point in the line of a page, `down` of the way from its top. */
  async at(title, down = 0.5, group = 'Pages') {
    const [x, y, , height] = await this.box(title, group);
    return [x + 140, y + height * down];
  }

  async box(title, group = 'Pages') {
    const find = ([title, group]) => {
      const lines = [...document.querySelectorAll(`[data-rune-a11y] [aria-label="${group}"] [role="treeitem"]`)];
      const rect = lines.find(line => line.textContent.trim() === title)?.getBoundingClientRect();
      return rect && [rect.x, rect.y, rect.width, rect.height];
    };
    let box;
    await until(async () => (box = await this.app.page.evaluate(find, [title, group])), 2);
    if (!box) throw new Error(`no "${title}" among the ${group}`);
    return box;
  }

  async click(title, group, options) {
    await this.app.page.mouse.click(...(await this.at(title, 0.5, group)), options);
    await sleep(200);
  }

  /** Lists the pages in one, or not: with the arrow in place of its icon. */
  async fold(title) {
    const [x, y, , height] = await this.box(title);
    const line = (await this.lines()).split(/ (?=\.|[A-Z])/).find(line => line.replace(/^\.+/, '') === title);
    const level = line.lastIndexOf('.') + 1;
    await this.app.page.mouse.move(x + 16 + 18 * level, y + height / 2);
    await sleep(250);
    await this.app.page.mouse.click(x + 16 + 18 * level, y + height / 2);
    await sleep(200);
  }

  /** Opens the menu of a page with its button, and presses a line of it. */
  async menu(title, item) {
    const [x, y, width, height] = await this.box(title);
    await this.app.page.mouse.move(x + 140, y + height / 2);
    await sleep(250);
    await this.app.page.mouse.click(x + width - 15, y + height / 2);
    await sleep(250);
    if (item) await this.app.click(item, 60);
  }
}

test('sidebar', null, async (app, check) => {
  const { page } = app;
  await app.store(NESTED);
  const sidebar = new Sidebar(app);
  const textLeft = async () => (await app.box('after'))[0];

  check('it is not there at first', (await sidebar.lines()) === '');
  const left = await textLeft();
  const button = `${await app.box('Sidebar')}`;
  await app.click('Sidebar', 10);
  check('its button shows it, with the pages', await sidebar.lists('Outside .Inside'), await sidebar.lines());
  check('and is where it was, to hide it again', `${await app.box('Sidebar')}` === button, [
    button,
    await app.box('Sidebar'),
  ]);
  check('the page moves aside', (await textLeft()) > left + 80, [left, await textLeft()]);
  await app.shot();

  await sidebar.click('Inside');
  check('a click opens a page', await until(async () => (await app.state()).title === 'Inside', 3));
  check('at its address', page.url().endsWith('#a1'), page.url());
  await sidebar.fold('Inside');
  check('the arrow lists the pages in it', await sidebar.lists('Outside .Inside ..Deepest'), await sidebar.lines());
  await page.keyboard.down('Alt');
  await sidebar.click('Deepest');
  await page.keyboard.up('Alt');
  check('Alt+click peeks', await until(async () => (await app.state()).peek?.title === 'Deepest', 3));
  await app.key('Escape');
  await sidebar.click('Outside');
  await until(async () => (await app.state()).title === 'Outside');

  await app.key('Control+Home', 'ArrowUp');
  await app.type('!');
  check(
    'a new title is there as it is typed',
    await sidebar.lists('Outside! .Inside ..Deepest'),
    await sidebar.lines(),
  );
  await app.key('Enter', 'ArrowDown', 'Delete');
  check('a page that is deleted goes', await sidebar.lists('Outside!'), await sidebar.lines());
  await app.key('Control+z');
  check('and comes back', await sidebar.lists('Outside! .Inside ..Deepest'), await sidebar.lines());

  await app.key('Control+Backslash');
  check('Ctrl+\\ hides it', await sidebar.lists(''), await sidebar.lines());
  check('and the page is where it was', (await textLeft()) === left, [left, await textLeft()]);
  await app.key('Control+Backslash');
  await page.reload();
  await app.started();
  check('it is there after a reload', await sidebar.lists('Outside! .Inside ..Deepest'), await sidebar.lines());

  await page.goto(`${page.url().split('#')[0]}#a2`);
  await until(async () => (await app.state()).title === 'Deepest');
  await sidebar.fold('Outside!');
  check('it folds', await sidebar.lists('Outside!'), await sidebar.lines());

  await app.click('New page', 20);
  check('New page makes one that is in no other', await sidebar.lists('Outside! Untitled'), await sidebar.lines());
  check('and opens it, at its title', (await app.focus()) === 'Page title' && (await app.state()).title === '');
  await app.type('Apart');
  check('it is named there', await sidebar.lists('Outside! Apart'), await sidebar.lines());
  const path = await page.evaluate(() => document.querySelector('[data-rune-a11y] [aria-label="Path"]').textContent);
  check('nothing is above it', path.trim() === 'Apart', path);
  await app.saved();
  await page.reload();
  await app.started();
  check('it is kept, and found by its address', (await app.state()).title === 'Apart', await app.state());
  check('and listed', await sidebar.lists('Outside! Apart'), await sidebar.lines());
  await sidebar.click('Outside!');
  await until(async () => (await app.state()).title === 'Outside!');

  await page.setViewportSize({ width: 420, height: 800 });
  await sleep(400);
  check('a narrow window has no room for it', await sidebar.lists(''), await sidebar.lines());
  await app.click('Sidebar', 10);
  check('there it is over the page', await sidebar.lists('Outside! Apart'), await sidebar.lines());
  await app.shot('narrow');
  await sidebar.click('Apart');
  await until(async () => (await app.state()).title === 'Apart');
  check('and goes when a page is chosen', await sidebar.lists(''), await sidebar.lines());
  await app.click('Sidebar', 10);
  await page.mouse.click(400, 500);
  check('or with a click beside it', await sidebar.lists(''), await sidebar.lines());
});

test(
  'search',
  null,
  async (app, check) => {
    const { page } = app;
    await app.store({ ...NESTED, 'notely:pages': '0 b1', 'notely:page-b1.notely': LONG });
    const title = async wanted => until(async () => (await app.state()).title === wanted, 3);
    /** The pages found, and the one Enter would open. */
    const found = () =>
      page.evaluate(() => {
        const options = [...document.querySelectorAll('[data-rune-a11y] [role="option"]')];
        const name = option => option.getAttribute('aria-label') ?? option.textContent;
        const chosen = options.find(option => option.ariaSelected === 'true');
        return `${options.map(name).join(' ')} > ${chosen ? name(chosen) : ''}`;
      });
    const finds = async wanted => until(async () => (await found()) === wanted, 3);

    await app.key('Control+Backslash');
    await app.click('Search', 20);
    check('a button in the sidebar opens it', (await app.focus()) === 'Search pages', await app.focus());
    check(
      'with all pages, and not the open one chosen',
      await finds('Outside Inside Deepest Long > Inside'),
      await found(),
    );
    await sleep(300);
    await app.shot();
    await app.type('inner');
    check('it looks in their texts', await finds('Inside > Inside'), await found());
    await app.shot('text');
    await app.click('Title only', 10);
    check('or not', await finds(' > '), await found());
    await app.key('Escape');
    check('Esc closes it', !(await app.has('dialog', 'Search')) && (await app.state()).mode === 'text');
    await app.type('typed ');
    check('and the keyboard is back', (await app.state()).blocks[0].includes('typed'), await app.state());

    await app.key('Control+k');
    await app.type('needle');
    check('Ctrl+K opens it', await finds('Long > Long'), await found());
    await app.shot('long');
    await app.key('Enter');
    check('Enter opens a page', await title('Long'), await app.state());
    const s = await app.state();
    check('where it was found', s.sel === '70:4 70:4', s.sel);
    const [, top] = await app.at('line 71.');
    check('which is in view', top > 0 && top < 800, top);

    await app.key('Control+p');
    check('what was opened last comes first', await finds('Long Outside Inside Deepest > Outside'), await found());
    await app.key('ArrowDown', 'ArrowDown', 'Alt+Enter');
    check(
      'Alt+Enter peeks',
      await until(async () => (await app.state()).peek?.title === 'Deepest', 3),
      await app.state(),
    );
    await app.key('Control+k');
    check('the page peeked at counts too', await finds('Deepest Long Outside Inside > Deepest'), await found());
    await sleep(300);
    await page.mouse.click(...(await app.at('Inside', 60)));
    check('a click opens one', await title('Inside'), await app.state());

    await app.key('Control+k');
    await page.mouse.click(5, 795);
    check('a click beside it closes it', !(await app.has('dialog', 'Search')));

    await page.setViewportSize({ width: 390, height: 700 });
    await app.key('Control+k');
    await sleep(400);
    await app.shot('narrow');
    const [x, , width] = await app.box('Close');
    check('it fits a narrow window', x >= 0 && x + width <= 390, [x, width]);
    await app.click('Close', 10);
    check('where a button closes it', !(await app.has('dialog', 'Search')));
  },
  { viewport: { width: 1200, height: 800 } },
);

test('moving-pages', null, async (app, check) => {
  const { page } = app;
  await app.store({
    ...NESTED,
    'notely:page-b1.notely': doc('Apart' + PLAIN, 'p00\tapart text\t'),
    'notely:pages': '0 b1',
  });
  const sidebar = new Sidebar(app);
  await app.key('Control+Backslash');
  await sidebar.fold('Inside');
  check(
    'pages in others and apart are listed',
    await sidebar.lists('Outside .Inside ..Deepest Apart'),
    await sidebar.lines(),
  );

  /** Drags from one point to another, and looks before letting go. */
  const drag = async (from, to, shot) => {
    await app.drag(from, to, shot);
    await sleep(300);
  };
  await drag(await sidebar.at('Apart'), await sidebar.at('Outside', 0.1), 'before');
  check('one is dropped above another', await sidebar.lists('Apart Outside .Inside ..Deepest'), await sidebar.lines());
  check('and is not opened by that', (await app.state()).title === 'Outside');
  await drag(await sidebar.at('Apart'), await sidebar.at('Inside'), 'into');
  check('or into another', await sidebar.lists('Outside .Inside ..Deepest ..Apart'), await sidebar.lines());
  await drag(await sidebar.at('Apart'), await sidebar.at('Deepest', 0.1));
  check('and in there above one', await sidebar.lists('Outside .Inside ..Apart ..Deepest'), await sidebar.lines());
  await drag(await sidebar.at('Inside'), await sidebar.at('Inside', 0.9));
  check('a small move is no click', (await app.state()).title === 'Outside');
  await drag(await sidebar.at('Outside'), await sidebar.at('Deepest'));
  check('but not into one in it', await sidebar.lists('Outside .Inside ..Apart ..Deepest'), await sidebar.lines());

  const [x, y] = await sidebar.at('Deepest');
  await drag([x, y], [x, y + 200], 'end');
  check('below them all it is apart', await sidebar.lists('Outside .Inside ..Apart Deepest'), await sidebar.lines());
  await sidebar.click('Inside');
  let s = await app.state();
  check('the page it was in has it no more', s.title === 'Inside' && !s.blocks.join().includes('162'), s.blocks);

  // Out of the text.
  await drag(await app.at('Apart, page', 30), await sidebar.at('Outside', 0.1), 'link');
  check('a link is dragged to the list', await sidebar.lists('Apart Outside .Inside Deepest'), await sidebar.lines());
  await sidebar.click('Outside');
  const link = await app.at('Inside, page', 0);
  await page.mouse.move(link[0] + 30, link[1]);
  await sleep(350);
  await drag([link[0] - 10, link[1]], await sidebar.at('Deepest', 0.9), 'grip');
  check('and by its handle', await sidebar.lists('Apart Outside Deepest Inside'), await sidebar.lines());
  s = await app.state();
  check('which takes it out of the text', !s.blocks.some(b => b.startsWith('Page')), s.blocks);

  await app.click('after', 10);
  await app.key('Control+z');
  check(
    'undo brings it back there',
    (await app.state()).blocks.some(b => b.startsWith('Page')),
  );
  await app.key('Control+Shift+z');

  await page.mouse.move(...(await sidebar.at('Apart')));
  await page.mouse.down();
  await page.mouse.move(...(await sidebar.at('Outside', 0.9)), { steps: 5 });
  await app.key('Escape');
  await page.mouse.up();
  check('Esc drops nothing', await sidebar.lists('Apart Outside Deepest Inside'), await sidebar.lines());

  await page.reload();
  await app.started();
  check('it is kept so', await sidebar.lists('Apart Outside Deepest Inside'), await sidebar.lines());

  // Out of the list, into the text.
  await sidebar.click('Outside');
  const after = await app.at('after', 40, 24);
  await drag(await sidebar.at('Apart'), after, 'text');
  s = await app.state();
  check('one is dropped into the text', s.blocks.at(-1).startsWith('Page') && s.title === 'Outside', s.blocks);
  check('and is in that page then', await sidebar.lists('Outside .Apart Deepest Inside'), await sidebar.lines());
  await drag(await app.at('Apart, page', 30), await app.at('task', 40, 2));
  s = await app.state();
  check('a link moves within the text', s.blocks[1].startsWith('Page') && s.blocks.length === 4, s.blocks);

  const [x0, y0] = await sidebar.box('Outside');
  await page.mouse.click(x0 + 20, y0 - 15);
  check('the list folds', await sidebar.lists(''), await sidebar.lines());
});

test('page-menu', null, async (app, check) => {
  const { page } = app;
  await app.store(NESTED);
  const sidebar = new Sidebar(app);
  await app.key('Control+Backslash');
  await sidebar.lists('Outside .Inside');

  await sidebar.menu('Inside');
  const items = (await app.tree()).filter(line => /^menuitem/.test(line)).join();
  check('the dots open a menu', /Duplicate.*Rename.*Remove.*Add to favorites/.test(items), items);
  await app.shot();
  await app.key('Escape');
  check('Esc closes it', !(await app.has('menuitem')));
  await sidebar.click('Inside', 'Pages', { button: 'right' });
  check('so does a right click open it', await app.has('menuitem', 'Rename'));

  await app.click('Rename', 60);
  await app.type('Named');
  await app.key('Enter');
  check('Rename takes a new title', await sidebar.lists('Outside .Named'), await sidebar.lines());
  check('also where the page is led to', Boolean(await app.box('Named, page')));
  await app.key('End');
  await app.type('+');
  let s = await app.state();
  check('and gives the keyboard back', s.blocks[0] === 'Paragraph|0|before+', s);
  await sidebar.menu('Outside', 'Rename');
  await app.type('Home');
  await page.mouse.click(700, 600);
  s = await app.state();
  check('a click elsewhere takes it too, in an open page', s.title === 'Home', s.title);
  await sidebar.menu('Home', 'Rename');
  await app.type('No');
  await app.key('Escape');
  check('Esc does not', await sidebar.lists('Home .Named'), await sidebar.lines());

  await sidebar.menu('Named', 'Duplicate');
  check('Duplicate puts a copy below', await sidebar.lists('Home .Named .Named (copy)'), await sidebar.lines());
  await sidebar.fold('Named (copy)');
  check('with copies of its pages', await sidebar.lists('Home .Named .Named (copy) ..Deepest'), await sidebar.lines());

  check('no favorites at first', (await sidebar.lines('Favorites')) === '' && !(await app.has('button', 'Favorites')));
  await sidebar.menu('Deepest', 'Add to favorites');
  check('a favorite is above the pages', await sidebar.lists('Deepest', 'Favorites'), await sidebar.lines('Favorites'));
  await app.drag(await sidebar.at('Named'), await sidebar.at('Deepest', 0.1, 'Favorites'), 'favorite');
  check('one is dragged there', await sidebar.lists('Named Deepest', 'Favorites'), await sidebar.lines('Favorites'));
  check('and stays where it is', await sidebar.lists('Home .Named .Named (copy) ..Deepest'), await sidebar.lines());
  await sidebar.click('Deepest', 'Favorites');
  check('a favorite opens', await until(async () => (await app.state()).title === 'Deepest', 3));

  await sidebar.menu('Named (copy)', 'Remove');
  check('Remove takes a page away', await sidebar.lists('Home .Named'), await sidebar.lines());
  check('with those in it, and leaves them', (await app.state()).title === 'Home', await app.state());
  check('also as favorites', await sidebar.lists('Named', 'Favorites'), await sidebar.lines('Favorites'));
  await app.shot('removed');
  await app.click('Undo', 10);
  check('Undo brings it back', await sidebar.lists('Home .Named .Named (copy) ..Deepest'), await sidebar.lines());
  check('and the favorite', await sidebar.lists('Named Deepest', 'Favorites'), await sidebar.lines('Favorites'));

  await sidebar.click('Deepest', 'Favorites', { button: 'right' });
  await app.click('Remove from favorites', 60);
  await sidebar.click('Named', 'Favorites', { button: 'right' });
  await app.click('Remove from favorites', 60);
  check('without favorites the group goes', !(await app.has('button', 'Favorites')));
});

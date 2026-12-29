// The site: loading and saving the app itself, before it runs.
import fs from 'node:fs';
import path from 'node:path';
import { sha256, until } from './harness.mjs';
import { root, savingSite, savingUrl, test, url } from './suite.mjs';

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

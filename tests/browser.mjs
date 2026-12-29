// The app in a real browser: real keys and mouse, and the accessibility tree
// screen readers get. `make test-browser`, or `node browser.mjs DIR [test]`
// for the tests of the build in DIR with that name.
import { App, launchBrowser, sleep } from './harness.mjs';
import { only, savingSite, savingUrl, site, tests, url } from './suite.mjs';
import './editing.mjs';
import './pages.mjs';
import './site.mjs';

/** Letters sent to a page in the background are lost, so each has a browser. */
const WORKERS = Number(process.env.WORKERS ?? 5);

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

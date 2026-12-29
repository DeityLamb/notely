// What the browser tests share: the served build, documents to start with, and
// the list of tests.
import path from 'node:path';
import { Site } from './harness.mjs';

export const [root = '../target/browser-test', only = ''] = process.argv.slice(2);

export const site = await new Site(path.resolve(root)).start();
export const url = `http://127.0.0.1:${site.port}/`;
// The app saves itself for later visits only where it is not worked on.
export const savingSite = await new Site(path.resolve(root)).start();
export const savingUrl = `http://notely.test:${savingSite.port}/`;

/** A document in the app's own format (crates/core/src/store.rs). */
export const doc = (title, ...blocks) => ['notely 2', title, ...blocks].join('\n');
/** After the title of a page: it has no icon and no cover. */
export const PLAIN = '\t\t';
export const BASIC = doc(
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

export const TALL = doc('Tall' + PLAIN, ...Array.from({ length: 80 }, (_, i) => `p00\tline ${i}.\t`));

export const tests = [];

/**
 * Adds a test, which opens the app with `document` saved. `run` gets the app,
 * a `check(what, passed, saw)`, and a `note(text)` for the results.
 */
export function test(name, document, run, options) {
  tests.push({ name, document, run, options });
}

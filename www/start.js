// Opens the app, showing the loading screen of index.html meanwhile.
//
// On the first visit the app is downloaded, which takes a while. The service
// worker (sw.js) then saves it, and later visits open the saved copy.

const SCRIPT = "./pkg/notely.js";
const PROGRAM = "./pkg/notely_bg.wasm";

const loading = document.getElementById("loading");
const bar = document.getElementById("bar");
const note = document.getElementById("note");
const retry = document.getElementById("retry");

const canSave = supportsSaving();
/** Settles once the program just downloaded is saved. */
let programSaved = Promise.resolve();

keepShortcutsFromBrowser();
retry.addEventListener("click", () => location.reload());

try {
  await openApp();
} catch (error) {
  showFailure(error);
  throw error;
}
loading.remove();

if (canSave) {
  saveForLater().catch((error) => console.warn("notely: could not be saved for later visits:", error));
}

// ---- opening ----

async function openApp() {
  const isSaved = navigator.serviceWorker?.controller;
  if (isSaved) {
    await run(SCRIPT, fetchProgram(PROGRAM));
    return;
  }

  await import("./pkg/build.js"); // Sets self.BUILD.
  const { version, size, download } = self.BUILD;
  showDownload(download);
  // The version keeps the browser from mixing files of two versions.
  await run(`${SCRIPT}?v=${version}`, downloadProgram(version, size));
}

async function run(script, program) {
  const [{ default: init }, response] = await Promise.all([import(script), program]);
  await init({ module_or_path: response });
}

async function fetchProgram(address) {
  const response = await fetch(address);
  if (!response.ok) {
    throw new Error(`the server answered ${response.status}`);
  }
  return response;
}

/** Fetches the program, showing how far it is and saving a copy. */
async function downloadProgram(version, size) {
  let { body } = await fetchProgram(`${PROGRAM}?v=${version}`);
  if (canSave) {
    const [used, copy] = body.tee();
    body = used;
    programSaved = saveProgram(version, copy);
    // `saveForLater` reports it. The app runs without a saved copy too.
    programSaved.catch(() => {});
  }
  return programResponse(body.pipeThrough(countBytes((read) => showProgress(read / size))));
}

function programResponse(body) {
  return new Response(body, { headers: { "content-type": "application/wasm" } });
}

function countBytes(report) {
  let read = 0;
  return new TransformStream({
    transform(chunk, controller) {
      read += chunk.length;
      report(read);
      controller.enqueue(chunk);
    },
  });
}

// ---- saving ----

function supportsSaving() {
  // While working on the app, a reload has to show what was just built.
  const isLocal = ["localhost", "127.0.0.1"].includes(location.hostname);
  // Previews of pull requests are thrown away.
  const isPreview = location.pathname.includes("/pr-preview/");
  // Browsers have service workers only over https.
  return "serviceWorker" in navigator && !isLocal && !isPreview;
}

/** Puts the program where sw.js looks for it, so that it is downloaded once. */
async function saveProgram(version, body) {
  const cache = await caches.open(`notely-${version}`);
  await cache.put(PROGRAM, programResponse(body));
}

/** Has the service worker save the app, or a newer version of it. */
async function saveForLater() {
  await programSaved;
  const registration = await navigator.serviceWorker.register("sw.js", { updateViaCache: "none" });

  // The worker of a newer version waits until it is told to take over. It can
  // at any time from now on: this page has loaded all it needs.
  const takeOver = () => registration.waiting?.postMessage("take over");
  const watchNewWorker = () => registration.installing?.addEventListener("statechange", takeOver);
  registration.addEventListener("updatefound", watchNewWorker);
  watchNewWorker();
  takeOver();
}

// ---- the loading screen ----

function showDownload(bytes) {
  const megabytes = Math.max(1, Math.round(bytes / 1e6));
  note.textContent = `Downloading the app, ${megabytes} MB.`;
  if (canSave) {
    note.textContent += " After this it opens at once.";
  }
}

function showProgress(part) {
  bar.setAttribute("aria-valuenow", Math.floor(part * 100));
  bar.firstElementChild.style.transform = `scaleX(${part})`;
}

function showFailure(error) {
  note.textContent = `Notely could not start: ${error.message ?? error}`;
  bar.hidden = true;
  retry.hidden = false;
  loading.style.animation = "none"; // Shows it at once.
}

// ---- the keyboard ----

/**
 * Keeps the browser from acting on the editor's own shortcuts: Ctrl+K would
 * open its search, Ctrl+B its bookmarks, Ctrl+U the page source. The app still
 * receives the key.
 */
function keepShortcutsFromBrowser() {
  const withCtrl = ["a", "b", "e", "i", "k", "u"];
  const withCtrlShift = ["s", "x", "arrowup", "arrowdown"];

  const isShortcut = (event) => {
    if (!(event.ctrlKey || event.metaKey) || event.altKey) return false;
    const key = event.key.toLowerCase();
    if (!event.shiftKey) return withCtrl.includes(key);
    return withCtrlShift.includes(key) || /^Digit[0-9]$/.test(event.code);
  };

  const beforeTheApp = { capture: true };
  addEventListener("keydown", (event) => isShortcut(event) && event.preventDefault(), beforeTheApp);
}

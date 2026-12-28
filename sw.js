// The service worker: keeps the app on the device, so that it opens without a
// download and without a connection.
//
// On every visit the browser checks whether this file or build.js has changed.
// If so, it installs the new worker, which saves the new version, while the
// old worker goes on serving the old one. The page (start.js) then tells the
// new worker to take over, and the next visit opens the new version.

importScripts("pkg/build.js"); // Sets self.BUILD, see tools/build_info.py.

const PREFIX = "notely-"; // start.js saves the program under the same name.
const CACHE = PREFIX + BUILD.version;

/** SHA-256 of every file of the app, by its address. */
const FILES = new Map(
  Object.entries(BUILD.files).map(([path, hash]) => [new URL(path, registration.scope).href, hash]),
);

addEventListener("install", (event) => {
  event.waitUntil(saveAll());
});

addEventListener("message", (event) => {
  if (event.data === "take over") skipWaiting();
});

addEventListener("activate", (event) => {
  event.waitUntil(removeOldVersions());
});

addEventListener("fetch", (event) => {
  const { origin, pathname } = new URL(event.request.url);
  const address = origin + pathname.replace(/\/index\.html$/, "/");
  if (event.request.method === "GET" && FILES.has(address)) {
    event.respondWith(serve(event.request, address));
  }
});

async function serve(request, address) {
  const cache = await caches.open(CACHE);
  const saved = await cache.match(address);
  return saved ?? fetch(request);
}

/** Saves every file of this version, or none. */
async function saveAll() {
  const cache = await caches.open(CACHE);
  try {
    await Promise.all([...FILES].map(([address, hash]) => save(cache, address, hash)));
  } catch (error) {
    await caches.delete(CACHE);
    throw error;
  }
}

async function save(cache, address, hash) {
  // On the first visit the page has saved the program already.
  const saved = await cache.match(address);
  if (saved && (await sha256(await saved.arrayBuffer())) === hash) return;

  const response = await fetch(`${address}?v=${BUILD.version}`, { cache: "no-cache" });
  if (!response.ok) {
    throw new Error(`${address}: the server answered ${response.status}`);
  }
  // While a new version is being published, the server can send files of both.
  const content = await response.arrayBuffer();
  if ((await sha256(content)) !== hash) {
    throw new Error(`${address} is of another version`);
  }
  const headers = { "content-type": response.headers.get("content-type") };
  await cache.put(address, new Response(content, { headers }));
}

async function removeOldVersions() {
  const names = await caches.keys();
  const old = names.filter((name) => name.startsWith(PREFIX) && name !== CACHE);
  await Promise.all(old.map((name) => caches.delete(name)));
}

async function sha256(content) {
  const digest = await crypto.subtle.digest("SHA-256", content);
  const hex = (byte) => byte.toString(16).padStart(2, "0");
  return Array.from(new Uint8Array(digest), hex).join("");
}

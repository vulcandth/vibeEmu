import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { latestCompleteRelease, updateLinks } from "../docs/assets/downloads.js";

const url = "https://github.com/vulcandth/vibeEmu/releases/";
const html = readFileSync(new URL("../docs/get/index.html", import.meta.url), "utf8");
const base = html.match(/data-release="([^"]+)"/)[1];
const filenames = Array.from(html.matchAll(/data-file="([^"]+)"/g), match => match[1]);

function release(tag, names = filenames) {
  return { tag_name: tag, draft: false, prerelease: false,
    assets: names.map(name => ({ name, state: "uploaded", size: 1024,
      browser_download_url: url + "download/" + tag + "/" + name })) };
}

function find(entries) {
  return latestCompleteRelease(entries, "app-v1.0.0", filenames);
}

test("the static download page already has all the packages and checksums", () => {
  assert.equal(filenames.length, 18);
  assert.equal(new Set(filenames).size, 18);
  for (const name of ["vibeEmu-android.apk", "vibeEmu-libretro-android-arm64-v8a.zip", "SHA256SUMS.txt"])
    assert.ok(filenames.includes(name));
  for (const file of release(base).assets) assert.ok(html.includes('href="' + file.browser_download_url + '"'));
  assert.ok(html.includes('href="' + url + 'tag/' + base + '"'));
});

test("core releases, drafts, previews, older builds and malformed tags leave the page alone", () => {
  assert.equal(find([null, release("core-v2.0.0"), release("app-v1.1.0-preview.1"),
    release("app-v1.2.3+local"), release("app-v1.1.00"), release("app-v3.0.0\n"),
    release("app-v1.0.0"), release("app-v0.9.9"), release("app-v1.2.3/other"),
    release("app-v9999999999999999999999.0.0"), { ...release("app-v1.1.0"), draft: true },
    { ...release("app-v1.3.0"), prerelease: true }, { ...release("app-v1.4.0"), draft: undefined }]), undefined);
  assert.equal(find({ message: "rate limited" }), undefined);
  assert.equal(find([]), undefined);
});

test("the newest complete release wins in numeric order", () => {
  assert.equal(find([release("app-v1.10.2"), release("app-v1.9.9"), release("app-v1.10.1"),
    release("app-v2.0.0", ["vibeEmu-android.apk"])]), "app-v1.10.2");
});

test("partial, empty, redirected or malformed assets never replace working links", () => {
  for (const name of filenames)
    assert.equal(find([release("app-v1.0.1", filenames.filter(n => n !== name))]), undefined);
  for (const change of [{ state: "new" }, { size: 0 }, { size: "1" }, { browser_download_url: "https://example.org/file" }]) {
    const broken = release("app-v1.0.2");
    Object.assign(broken.assets[0], change);
    assert.equal(find([broken, release("app-v1.0.1")]), "app-v1.0.1");
  }
});

test("a patch changes every download, the version and its release notes together", () => {
  const links = filenames.map(file => ({ dataset: { file } }));
  const nodes = { "[data-notes]": {}, "[data-version]": {} };
  const page = { dataset: { release: "app-v1.0.0" }, querySelectorAll: () => links,
    querySelector: selector => nodes[selector] };
  const next = release("app-v1.0.1");
  updateLinks(page, [next]);
  updateLinks(page, [release("app-v1.0.0")]);
  assert.equal(page.dataset.release, next.tag_name);
  assert.equal(nodes["[data-version]"].textContent, "1.0.1");
  assert.equal(nodes["[data-notes]"].href, url + "tag/" + next.tag_name);
  assert.deepEqual(links.map(a => a.href), next.assets.map(a => a.browser_download_url));
});

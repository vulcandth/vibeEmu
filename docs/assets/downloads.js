// The static page is a working release. Only advance the entire set together.
const releasesUrl = "https://github.com/vulcandth/vibeEmu/releases/";
const stable = /^app-v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;

function versionOf(tag) {
  if (typeof tag !== "string") return;
  const parts = stable.exec(tag);
  if (!parts || parts[0] !== tag) return;
  const version = parts.slice(1).map(Number);
  if (version.every(Number.isSafeInteger)) return version;
}

function newer(version, best) {
  for (let i = 0; i < version.length; i++) {
    if (version[i] !== best[i]) return version[i] > best[i];
  }
  return false;
}

function assetUrl(tag, name) {
  return releasesUrl + "download/" + tag + "/" + name;
}

export function latestCompleteRelease(releases, baseline, names) {
  let best = versionOf(baseline);
  if (!best || !names.length || !Array.isArray(releases)) return;
  let selected;
  for (const release of releases) {
    if (release?.draft !== false || release.prerelease !== false || !Array.isArray(release.assets)) continue;
    const tag = release.tag_name;
    const version = versionOf(tag);
    if (!version || !newer(version, best)) continue;
    const complete = names.every(name => release.assets.some(file =>
      file?.name === name && file.state === "uploaded" && Number.isSafeInteger(file.size) &&
      file.size > 0 && file.browser_download_url === assetUrl(tag, name)));
    if (!complete) continue;
    best = version;
    selected = tag;
  }
  return selected;
}

export function updateLinks(page, releases) {
  const downloads = Array.from(page.querySelectorAll("a[data-file]"));
  const tag = latestCompleteRelease(releases, page.dataset.release, downloads.map(a => a.dataset.file));
  if (!tag) return;
  for (const anchor of downloads) anchor.href = assetUrl(tag, anchor.dataset.file);
  page.querySelector("[data-notes]").href = releasesUrl + "tag/" + tag;
  page.querySelector("[data-version]").textContent = tag.slice("app-v".length);
  page.dataset.release = tag;
}

async function displayReleases() {
  const page = document.querySelector("[data-release]");
  if (!page) return;
  const response = await fetch("https://api.github.com/repos/vulcandth/vibeEmu/releases?per_page=100",
    { credentials: "omit", referrerPolicy: "no-referrer" });
  if (response.ok) updateLinks(page, await response.json());
}

if (typeof document !== "undefined") displayReleases().catch(() => {});

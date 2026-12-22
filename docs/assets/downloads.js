// Names follow the desktop workflows. Show only published files on this repository.
const packages = [];
for (const [arch, label] of [["x86_64", "x64"], ["aarch64", "ARM64"]]) {
  const windows = "vibeEmu-windows-" + arch + "-pc-windows-msvc";
  const linux = "vibeEmu-linux-" + arch + "-unknown-linux-gnu";
  packages.push(
    [windows + "-setup.exe", "Windows", label, "Setup"],
    [windows + ".zip", "Windows", label, "Portable ZIP"],
    [linux + ".deb", "Linux", label, "Debian package"],
    [linux + ".tar.gz", "Linux", label, "Portable tar.gz"],
  );
}
packages.push(
  ["vibeEmu.dmg", "macOS", "Apple silicon and Intel", "Disk image"],
  ["vibeEmu.app.zip", "macOS", "Apple silicon and Intel", "App ZIP"],
);

const releasesUrl = "https://github.com/vulcandth/vibeEmu/releases/";
const stable = /^app-v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;

function newer(version, best) {
  for (let i = 0; i < version.length; i++) {
    if (version[i] !== best[i]) return version[i] > best[i];
  }
  return false;
}

export function desktopRelease(releases) {
  if (!Array.isArray(releases)) return;
  let best;
  for (const release of releases) {
    const tag = release?.tag_name;
    const match = typeof tag === "string" && tag.match(stable);
    if (!match || release.draft || release.prerelease || !Array.isArray(release.assets)) continue;
    const version = match.slice(1).map(Number);
    if (!version.every(Number.isSafeInteger) || (best && !newer(version, best.version))) continue;
    const files = [];
    for (const [name, system, arch, kind] of packages) {
      const url = releasesUrl + "download/" + tag + "/" + name;
      if (release.assets.some(a => a?.name === name && a.state === "uploaded" && a.size > 0 && a.browser_download_url === url)) {
        files.push({ url, system, arch, kind });
      }
    }
    if (files.length) best = { tag, version, files };
  }
  return best;
}

function link(label, href) {
  const node = document.createElement("a");
  node.href = href;
  node.textContent = label;
  return node;
}

async function displayReleases() {
  const response = await fetch("https://api.github.com/repos/vulcandth/vibeEmu/releases?per_page=100",
    { credentials: "omit", referrerPolicy: "no-referrer" });
  if (!response.ok) return;
  const result = desktopRelease(await response.json());
  if (!result) return;

  const section = document.querySelector("#binaries");
  const heading = section.querySelector(".release");
  heading.href = releasesUrl + "tag/" + result.tag;
  heading.textContent = "Release " + result.version.join(".");
  const list = section.querySelector("ul");
  for (const system of ["Windows", "macOS", "Linux"]) {
    const files = result.files.filter(f => f.system === system);
    if (!files.length) continue;
    const row = document.createElement("li");
    const title = document.createElement("strong");
    title.textContent = system;
    const downloads = document.createElement("div");
    for (const file of files) {
      const anchor = link(file.kind + " (" + file.arch + ")", file.url);
      anchor.setAttribute("aria-label", "Download for " + system + ", " + anchor.textContent);
      downloads.append(anchor);
    }
    row.append(title, downloads);
    list.append(row);
  }
  document.querySelector("#availability").prepend(link("Desktop", "#binaries"), " · ");
  section.hidden = false;
}

// Builds, the demo and the releases link remain available even when offline,
// rate limited, or before the first desktop release.
if (typeof document !== "undefined") displayReleases().catch(() => {});

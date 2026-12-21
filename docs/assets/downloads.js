// Release workflows on main define these five desktop package names.
// Do not present crate releases, workflow artifacts or source archives as apps.
const packages = new Map([
  ["vibeEmu-windows-x86_64-pc-windows-msvc.zip", "Windows x64"],
  ["vibeEmu-windows-aarch64-pc-windows-msvc.zip", "Windows ARM64"],
  ["vibeEmu-linux-x86_64-unknown-linux-gnu.tar.gz", "Linux x64"],
  ["vibeEmu-linux-aarch64-unknown-linux-gnu.tar.gz", "Linux ARM64"],
  ["vibeEmu.app.zip", "macOS Universal"],
]);

export function desktopRelease(releases) {
  if (!Array.isArray(releases)) return;
  for (const release of releases) {
    const tag = release?.tag_name;
    if (!tag || release.draft || release.prerelease || /^core[-/]/i.test(tag) || !Array.isArray(release.assets)) continue;
    const base = "https://github.com/vulcandth/vibeEmu/releases/download/" + encodeURIComponent(tag) + "/";
    const files = [];
    for (const [name, label] of packages) {
      const url = base + name;
      if (release.assets.some(a => a.name === name && a.state === "uploaded" && a.browser_download_url === url)) {
        files.push({ url, label });
      }
    }
    if (files.length) return { tag, files };
  }
}

async function displayReleases() {
  const response = await fetch("https://api.github.com/repos/vulcandth/vibeEmu/releases?per_page=100",
    { credentials: "omit", referrerPolicy: "no-referrer" });
  if (!response.ok) return;
  const result = desktopRelease(await response.json());
  if (!result) return;
  const section = document.querySelector("#binaries");
  const list = section.querySelector("ul");
  section.querySelector("p").textContent = "Release " + result.tag;
  for (const file of result.files) {
    const anchor = document.createElement("a");
    anchor.href = file.url;
    anchor.textContent = file.label;
    const item = document.createElement("li");
    item.append(anchor);
    list.append(item);
  }
  document.querySelector("#availability").textContent = "Get a desktop package, build from source or try the Cloudrise demo.";
  section.hidden = false;
}

// Builds, the demo and the releases link remain available even when offline,
// rate limited, or before the first desktop release.
if (typeof document !== "undefined") displayReleases().catch(() => {});

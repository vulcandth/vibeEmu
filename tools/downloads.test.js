import test from "node:test";
import assert from "node:assert/strict";
import { desktopRelease } from "../docs/assets/downloads.js";

function mock(tag, name = "vibeEmu.app.zip") {
  const url = "https://github.com/vulcandth/vibeEmu/releases/download/" + tag + "/" + name;
  return { tag_name: tag, assets: [{ state: "uploaded", size: 1024, name, browser_download_url: url }] };
}

test("source, crates, draft and prerelease builds do not advertise an app", () => {
  assert.equal(desktopRelease([
    mock("core-v0.1.0"), mock("app-v0.1.0-preview.2"), mock("unrelated"), mock("app-v0.0.1", "Source.zip"), mock("app-v0.0.2", "debug.apk"),
    { ...mock("app-v0.0.3"), draft: true }, { ...mock("app-v0.0.4"), prerelease: true },
  ]), undefined);
  assert.equal(desktopRelease({ message: "rate limited" }), undefined);
  assert.equal(desktopRelease([]), undefined);
});

test("the newest stable release with desktop files wins", () => {
  const windows = mock("app-v0.0.2", "vibeEmu-windows-aarch64-pc-windows-msvc.zip");
  const linux = mock("app-v0.0.2", "vibeEmu-linux-x86_64-unknown-linux-gnu.tar.gz");
  const release = desktopRelease([mock("core-v3"), {
    ...windows, assets: [...linux.assets, ...windows.assets, ...mock("app-v0.0.2").assets],
  }, mock("app-v0.0.1")]);
  assert.equal(release.tag, "app-v0.0.2");
  assert.deepEqual(release.files.map(f => f.kind), ["Portable tar.gz", "Portable ZIP", "App ZIP"]);
  assert.equal(release.files[1].url, windows.assets[0].browser_download_url);
});

test("unpublished, mismatched and off-site assets stay hidden", () => {
  const a = mock("app-v0.0.4"), b = mock("app-v0.0.5"), c = mock("app-v0.0.6");
  a.assets[0].state = "starter";
  b.assets[0].browser_download_url = "https://example.org/vibeEmu.app.zip";
  c.assets = a.assets.map(file => ({ ...file, state: "uploaded" }));
  const empty = mock("app-v0.1.0");
  empty.assets[0].size = 0;
  assert.equal(desktopRelease([a, b, c, empty]), undefined);
});

test("both installer and portable options appear for all five desktop targets", () => {
  const tag = "app-v1.10.2";
  const names = ["vibeEmu.dmg", "vibeEmu.app.zip"];
  for (const arch of ["x86_64", "aarch64"]) {
    const win = "vibeEmu-windows-" + arch + "-pc-windows-msvc";
    const linux = "vibeEmu-linux-" + arch + "-unknown-linux-gnu";
    names.push(win + "-setup.exe", win + ".zip", linux + ".deb", linux + ".tar.gz");
  }
  const release = desktopRelease([mock("app-v1.9.3"), mock("app-v1.10.2-preview.1"), {
    tag_name: tag, assets: names.map(n => mock(tag, n).assets[0]),
  }, mock("app-v2.0.0", "vibeEmu-android-preview.apk")]);
  assert.equal(release.tag, tag);
  assert.deepEqual(release.files.map(f => f.url.split("/").pop()).sort(), names.sort());
  assert.equal(release.files.filter(f => f.arch === "ARM64").length, 4);
});

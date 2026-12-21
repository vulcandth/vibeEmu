import test from "node:test";
import assert from "node:assert/strict";
import { desktopRelease } from "../docs/assets/downloads.js";

function mock(tag, name = "vibeEmu.app.zip") {
  const url = "https://github.com/vulcandth/vibeEmu/releases/download/" + tag + "/" + name;
  return { tag_name: tag, assets: [{ state: "uploaded", name, browser_download_url: url }] };
}

test("source, crates, draft and prerelease builds do not advertise an app", () => {
  assert.equal(desktopRelease([
    mock("core-v0.1.0"), mock("v1", "Source.zip"), mock("v2", "debug.apk"),
    { ...mock("v3"), draft: true }, { ...mock("v4"), prerelease: true },
  ]), undefined);
  assert.equal(desktopRelease({ message: "rate limited" }), undefined);
  assert.equal(desktopRelease([]), undefined);
});

test("the newest stable release with desktop files wins", () => {
  const windows = mock("v2", "vibeEmu-windows-aarch64-pc-windows-msvc.zip");
  const linux = mock("v2", "vibeEmu-linux-x86_64-unknown-linux-gnu.tar.gz");
  const release = desktopRelease([mock("core-v3"), {
    ...windows, assets: [...linux.assets, ...windows.assets, ...mock("v2").assets],
  }, mock("v1")]);
  assert.equal(release.tag, "v2");
  assert.deepEqual(release.files.map(f => f.label), ["Windows ARM64", "Linux x64", "macOS Universal"]);
  assert.equal(release.files[0].url, windows.assets[0].browser_download_url);
});

test("unpublished, mismatched and off-site assets stay hidden", () => {
  const a = mock("v4"), b = mock("v5"), c = mock("v6");
  a.assets[0].state = "starter";
  b.assets[0].browser_download_url = "https://example.org/vibeEmu.app.zip";
  c.assets = a.assets.map(file => ({ ...file, state: "uploaded" }));
  assert.equal(desktopRelease([a, b, c]), undefined);
});

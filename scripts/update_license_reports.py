#!/usr/bin/env python3
"""Build the workspace and crate notices from the same checked-in license texts."""

import argparse
from pathlib import Path
import shutil
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[1]
CRATES = ROOT / "crates"
TESTS = CRATES / "vibe-emu-core/tests"
MOBILE = CRATES / "vibe-emu-mobile/vendor/libmobile-0.2.2"
RCHEEVOS = CRATES / "vibe-emu-achievements/vendor/rcheevos-12.5.0"
REPORT = "THIRD_PARTY_LICENSES.md"


def prepare_templates(directory):
    """cargo-about registers each .hbs file in this directory as a partial."""
    shutil.copytree(ROOT / "scripts/licenses", directory, dirs_exist_ok=True)
    for name, path in {
        "rc_license": RCHEEVOS / "LICENSE",
        "lgpl": MOBILE / "COPYING.LESSER",
        "gpl": MOBILE / "COPYING",
        "vibe_tests": TESTS / "reference_data/vibe-gb-tests-LICENSE.txt",
        "mealybug": TESTS / "reference_screenshots/mealybug-tearoom-tests/LICENSE",
        "scribbltests": TESTS / "reference_screenshots/scribbltests/LICENSE",
    }.items():
        shutil.copyfile(path, directory / f"{name}.hbs")

    # The MD5 implementation retains its own copyright and permission notice.
    md5 = (RCHEEVOS / "src/rhash/md5.c").read_text(encoding="utf-8")
    notice, end, _ = md5.partition("*/")
    if not end or not notice.startswith("/*") or "Aladdin Enterprises" not in notice:
        raise ValueError("Check the notice in rcheevos' md5.c")
    (directory / "rc_md5.hbs").write_text(notice[2:].strip("\n ") + "\n", encoding="utf-8")

    # Both the glibc and ISC notices precede the first include.
    source = (MOBILE / "inet_pton.c").read_text(encoding="utf-8")
    header, marker, _ = source.partition("#include")
    if (
        not marker
        or "Free Software Foundation" not in header
        or "Internet Software Consortium" not in header
    ):
        raise ValueError("Check the notices in libmobile's inet_pton.c")
    (directory / "inet_pton.hbs").write_text(header.rstrip() + "\n", encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="fail if a report is stale")
    args = parser.parse_args()
    stale = False
    with tempfile.TemporaryDirectory() as tmp:
        directory = Path(tmp)
        prepare_templates(directory)
        for package in [ROOT, *sorted(p.parent for p in CRATES.glob("*/about.hbs"))]:
            report = package / REPORT
            shutil.copyfile(package / "about.hbs", directory / "report.hbs")
            config = package / "about.toml"
            command = [
                "cargo", "about", "generate", "--locked",
                "--manifest-path", package / "Cargo.toml",
                "--config", config if config.is_file() else ROOT / "about.toml",
                "--name", "report", directory,
            ]
            # cargo-about rejects redirected stdout under PowerShell. Use its
            # file output on every platform, then normalize the same UTF-8 text.
            rendered = directory / "rendered.md"
            subprocess.run([*command, "--output-file", rendered], cwd=ROOT, check=True)
            output = rendered.read_text(encoding="utf-8")
            # Some bundled notices carry trailing spaces, which otherwise
            # trigger git diff --check whenever cargo-about reorders them.
            lines = (line.rstrip(" \t") for line in output.rstrip().split("\n"))
            # The desktop reader embeds the report verbatim. Match the
            # repository's LF convention even when generating on Windows.
            generated = ("\n".join(lines) + "\n").encode("utf-8")
            if report.exists() and report.read_bytes() == generated:
                continue
            if args.check:
                print(f"Stale report: {report.relative_to(ROOT)}")
                stale = True
            else:
                report.write_bytes(generated)
                print(f"Updated {report.relative_to(ROOT)}")
    return int(stale)


if __name__ == "__main__":
    raise SystemExit(main())

"""Give all packages from a desktop build the same version (Python 3.11+)."""

import os
from pathlib import Path
import re
import tomllib

MANIFEST = Path(__file__).resolve().parents[1] / "crates/vibe-emu-ui/Cargo.toml"


def player_version() -> str:
    """Read the shared player version without compiling the workspace."""
    with (MANIFEST.parents[2] / "Cargo.toml").open("rb") as manifest:
        return tomllib.load(manifest)["workspace"]["package"]["version"]


def versions(base: str, tag: str, build: str) -> dict[str, str]:
    if not re.fullmatch(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}", base):
        raise ValueError("Expected a numeric desktop package version")
    if not re.fullmatch(r"[1-9][0-9]*", build):
        raise ValueError("Expected a positive build number")
    if tag:
        # Only a public app tag may identify a release. In particular, never
        # treat a crate publication or a branch name as a desktop version.
        if not re.fullmatch(rf"app-v{re.escape(base)}(-preview\.[1-9][0-9]*)?", tag):
            raise ValueError(f"Use app-v{base} or app-v{base}-preview.N for this checkout")
        version = tag.removeprefix("app-v")
    else:
        version = f"{base}-dev.{build}"
    return {
        "VIBEEMU_APP_VERSION": version,
        "VIBEEMU_VERSION_NUMBER": base,
        # In Debian version order the tilde puts a preview before the final build.
        "VIBEEMU_DEB_VERSION": version.replace("-", "~"),
    }


def main():
    with MANIFEST.open("rb") as manifest:
        package = tomllib.load(manifest)["package"]
    tag = os.getenv("APP_TAG", "")
    if os.getenv("GITHUB_REF_TYPE") == "tag":
        ref = os.environ["GITHUB_REF_NAME"]
        if tag and tag != ref:
            raise ValueError("The requested app version differs from the checked-out tag")
        tag = ref
    values = versions(player_version(), tag, os.environ["GITHUB_RUN_NUMBER"])
    maintainer = package["authors"][0]
    if len(maintainer.splitlines()) != 1 or maintainer.strip() != maintainer:
        raise ValueError("Use a single line for the package maintainer")
    values["VIBEEMU_DEB_MAINTAINER"] = maintainer
    print("Desktop version", values["VIBEEMU_APP_VERSION"])
    with Path(os.environ["GITHUB_ENV"]).open("a", encoding="utf-8") as env:
        for key, value in values.items():
            print(f"{key}={value}", file=env)


if __name__ == "__main__":
    main()

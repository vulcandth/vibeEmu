"""Check native release files before packaging. Never include the matched path in logs."""

import os
from pathlib import Path
import re
import sys


# Check build paths even when a different computer signs the package. CI images
# use well-known generic account names. The project alias is public as well.
BUILD_PATH = re.compile(
    rb"/(?:users|home)/+([^/:\x00\r\n]{1,128})/+(?:\.cargo|\.rustup|\.gradle|\.android|"
    rb"appdata|documents|desktop|downloads|projects|source|workspaces|src)/"
)
PUBLIC_ACCOUNTS = {b"runner", b"runneradmin", b"vulcandth"}


def check_binary(data: bytes) -> None:
    """Reject personal build paths in native UTF-8 strings and Windows wide strings."""
    home = Path.home().as_posix().lower().encode()
    for raw in (data, data.replace(b"\x00", b"")):
        normalized = raw.lower().replace(b"\\", b"/").replace(b"//", b"/")
        if (home not in (b"", b"/", b"/root") and home.rsplit(b"/", 1)[-1] not in PUBLIC_ACCOUNTS
                and home + b"/" in normalized):
            raise ValueError("The binary contains the local home directory. Rebuild with path remapping.")
        if any(match[1] not in PUBLIC_ACCOUNTS for match in BUILD_PATH.finditer(normalized)):
            raise ValueError("The binary contains a personal build path. Rebuild with path remapping.")


def build_environment() -> dict[str, str]:
    """Keep Rust source paths out of locally packaged players and libretro cores."""
    env = os.environ.copy()
    # Cargo's encoded form keeps spaces within a single argument. Preserve
    # existing flags, including an explicitly empty encoded value.
    sep = "\x1f"
    if "CARGO_ENCODED_RUSTFLAGS" in env:
        flags = env["CARGO_ENCODED_RUSTFLAGS"].split(sep)
    else:
        flags = env.get("RUSTFLAGS", "").split()
    home = Path.home()
    for prefix in dict.fromkeys([str(home), home.as_posix()]):
        flags.append(f"--remap-path-prefix={prefix}=/build")
    env["CARGO_ENCODED_RUSTFLAGS"] = sep.join(filter(None, flags))
    return env


if __name__ == "__main__":
    for binary in sys.argv[1:]:
        check_binary(Path(binary).read_bytes())

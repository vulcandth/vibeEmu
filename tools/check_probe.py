"""Test the exact Cloudrise downloads with the published Rust library."""
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory

PUBLIC = Path(__file__).resolve().parents[1] / "docs"


def check(project):
    (project / "src").mkdir()
    shutil.copyfile(PUBLIC / "examples/steering.rs", project / "src/main.rs")
    for suffix in ("gb", "sym"):
        name = f"Cloudrise.{suffix}"
        shutil.copyfile(PUBLIC / "cloudrise" / name, project / name)
    manifest = """[package]
name = "cloudrise-check"
version = "0.1.0"
edition = "2024"
publish = false

[dependencies]
vibe-emu-core = "=0.1.0"

[workspace]
"""
    (project / "Cargo.toml").write_text(manifest, encoding="utf-8")
    result = subprocess.run(["cargo", "run", "--quiet"], cwd=project, check=True,
                            text=True, stdout=subprocess.PIPE)
    print(result.stdout, end="")
    expected = [
        "Neutral   wX ($C0A3)   40 -> 40   no write",
        "Right     wX ($C0A3)   40 -> 41   write at 00:0267",
    ]
    assert result.stdout.splitlines() == expected, "Review the trace and update the walkthrough"
    page = (PUBLIC / "rom-hacking/index.html").read_text(encoding="utf-8")
    for value in ("$C0A3", "40 → 40", "40 → 41", "00:0267", "vibe-emu-core@=0.1.0"):
        assert value in page, value


if __name__ == "__main__":
    with TemporaryDirectory(prefix="cloudrise-") as folder:
        check(Path(folder))

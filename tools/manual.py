"""Reader and editorial checks for the original site manual."""
from pathlib import Path
import re

SOURCE = Path(__file__).resolve().parents[1] / "manual"
CHAPTERS = (
    "player", "hardware", "saves", "serial", "debugger",
    "conditions", "memory", "tools", "reference",
)
PAGES = {
    "start": ("Getting started", None, "Open a ROM, use the default controls and save a game on desktop or Android."),
    "manual": ("Technical manual", None, "Reference for the vibeEmu players, hardware, save files, serial devices, debugger and command line."),
}


def read(key):
    return (SOURCE / (key + ".md")).read_text(encoding="utf-8")


def source(slug):
    if slug == "manual":
        return "\n".join(read(chapter) for chapter in CHAPTERS)
    if slug == "start":
        return read(slug)
    raise ValueError(slug)


def check_text(name, text):
    """Flag long instructions and descriptions for review against STE Issue 9.

    This counts words conservatively. Technical terms may be multiple words
    and a menu label may contain spaces. Word counts do not check vocabulary,
    grammar, factual accuracy or the number of actions in a step.
    """
    issues = []
    fenced = re.sub(r"^```.*?^```[ \t]*$", "", text, flags=re.S | re.M)
    for block in re.split(r"\n\s*\n", fenced):
        block = block.strip()
        if not block or block.startswith("#"):
            continue
        if block.startswith("|"):
            units = [cell for row in block.splitlines() for cell in row.strip("|").split("|")]
        elif re.match(r"\d+\. ", block):
            units = block.splitlines()
        else:
            units = [block]
        for unit in units:
            step = bool(re.match(r"^\d+\. ", unit))
            unit = re.sub(r"^\d+\. ", "", unit)
            unit = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", unit)
            unit = re.sub(r"`[^`]+`", "term", unit)
            sentences = re.split(r"(?<=[.!?])\s+", unit.strip())
            if len(sentences) > 6:
                issues.append(f"{name}: long paragraph {unit[:72]}")
            for s in sentences:
                # Imperatives also occur outside numbered instructions.
                command = re.match(
                    r"^(?:Press|Tap|Click|Select|Open|Use|Save|Run|Enter|Type|Drag|Check|"
                    r"To |If |Before |After |On Android|On desktop)\b", s
                )
                limit = 20 if step or command else 25
                words = re.findall(r"[\w]+(?:[-+’'][\w]+)*", s)
                if len(words) > limit:
                    issues.append(f"{name}: {len(words)}/{limit} words: {s}")
    return issues


def check(repo, documents):
    expected = {"start", *CHAPTERS}
    assert {f.stem for f in SOURCE.glob("*.md")} == expected
    issues = [issue for k in sorted(expected) for issue in check_text(k, read(k))]
    assert not issues, "\n".join(issues)
    assert check_text("test", "1. " + "word " * 21)
    assert check_text("test", "word " * 26)
    assert not check_text("test", "1. " + "word " * 20)
    started = documents["start/index.html"]
    manual = documents["manual/index.html"]
    assert {"desktop", "android", "save-a-game"} <= started.ids
    required = {
        "install-the-desktop-player", "check-for-updates", "desktop-controls", "android-library", "models", "retroachievements", "save-states", "game-boy-printer",
        "network-link-cable", "four-player-adapter", "mobile-adapter-gb", "execution-commands", "addresses-and-symbols", "breakpoint-conditions",
        "watchpoints", "event-viewer", "timing-intervals", "video-memory", "sound-viewer",
        "command-line", "state-file-format", "troubleshooting", "technical-terms",
        "android-sessions", "update-a-rom-and-its-save", "touch-controls", "add-or-remove-buttons",
        "back-up-an-android-library", "cheat-codes",
    }
    assert required <= manual.ids, sorted(required - manual.ids)
    ui = (repo / "crates/vibe-emu-ui/src/main.rs").read_text(encoding="utf-8")
    args = ui.split("struct Args {", 1)[1].split("\n}", 1)[0]
    flags = {name.replace("_", "-") for name in re.findall(
        r"#\[arg\(long[^\n]*\]\s+(\w+):", args)}
    assert flags and len(flags) == args.count("#[arg(long"), "Check the clap option layout"
    reference = read("reference")
    documented = set(re.findall(r"^`--([a-z0-9-]+)", reference, re.M))
    if re.search(r"#\[command\([^\]]*\bversion\s*=", ui):
        flags.add("version")
    assert flags | {"help"} == documented, (flags | {"help"}) ^ documented
    for model in re.search(r"value_parser = \[([^\]]+)\]", args)[1].split(","):
        assert "`" + model.strip(' "') + "`" in read("hardware"), model
    examples = read("conditions")
    help_text = (repo / "docs/HELP.md").read_text(encoding="utf-8")
    for term in ["LY = 123 && A & %11 = 1", "F & $80 != 0", "SP < $D000", "[HL] != 0 && [$C000] = 42"]:
        assert term in examples and term in help_text, term
    print(f"Checked {len(CHAPTERS)} manual chapters and {len(documented)} command-line options.")

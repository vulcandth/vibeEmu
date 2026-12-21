"""Read only the ROM portion of TEST_STATUS.md. A case can span multiple models."""
from dataclasses import dataclass
from html import escape
from pathlib import Path
import re

from pages import BUILD, REPO, arrow

# Short descriptions of the cases we run, rather than claims about the
# entire upstream collection. Review these when adopting another suite.
SUITES = {
    "age": ("AGE", "When a scanline changes and how the CPU wakes from a halt"),
    "ashiepaws": ("Ashiepaws", "Memory reads and display behavior in Bully and Strikethrough"),
    "blargg": ("Blargg", "CPU instructions, memory timing, sound and sprite memory"),
    "cpp": ("CPP", "Reading cartridge clocks and selecting invalid memory banks"),
    "daid": ("Daid", "Color speed changes, the STOP instruction and palette changes"),
    "gambatte": ("Gambatte", "Overlapping sprites, interrupt timing and sound channels"),
    "gbmicrotest": ("GB Microtest", "Small programs that isolate individual hardware quirks"),
    "mattcurrie": ("Matt Currie", "The pictures drawn by DMG Acid2, CGB Acid2 and CGB Acid Hell"),
    "mbc3-tester": ("MBC3 Bank Tester", "Which part of a cartridge becomes visible after switching banks"),
    "mealybug": ("Mealybug Tearoom", "Graphics changes during a scanline, memory transfers and the clock"),
    "mmuszkow": ("gbprinter", "Every dot of a 160 × 112 test pattern printed through the serial port"),
    "mooneye": ("Mooneye", "Startup, timers, interrupts and cartridge bank switching"),
    "pinobatch": ("Pinobatch", "Screen synchronization and waking from HALT"),
    "rtc3test": ("RTC3test", "How the cartridge clock keeps time"),
    "same_suite": ("SameSuite", "The four sound channels and their timing"),
    "scribbltests": ("Scribbltests", "Scrolling, palette changes and the position of the window layer"),
    "shootout": ("Shootout", "Cartridge features, interrupt priority and Super Game Boy borders"),
    "turtle-tests": ("TurtleTests", "When the window layer first appears on screen"),
    "vibe_gb_tests": ("vibe-gb-tests", "How sprite data transfers affect the pixels the player sees"),
    "wilbertpol": ("Wilbert Pol", "Startup and instruction timing across hardware revisions"),
}

# Directories of assembly sources where possible. Three of our report
# headings group distinct projects, and Shootout also covers proposals.
SOURCE = {
    "age": "c-sp/age-test-roms/tree/master/src",
    "blargg": "retrio/gb-test-roms",
    "daid": "gbdev/GBEmulatorShootout/tree/main/testroms/daid",
    "gambatte": "pokemon-speedrunning/gambatte-core/tree/master/test/hwtests",
    "gbmicrotest": "aappleby/gbmicrotest/tree/main/tests",
    "mbc3-tester": "EricKirschenmann/MBC3-Tester-gb/tree/master/disassembly",
    "mealybug": "mattcurrie/mealybug-tearoom-tests",
    "mmuszkow": "mmuszkow/gbprinter",
    "mooneye": "Gekkio/mooneye-test-suite",
    "pinobatch": "pinobatch/little-things-gb",
    "rtc3test": "aaaaaa123456789/rtc3test",
    "same_suite": "LIJI32/SameSuite",
    "scribbltests": "Ashiepaws/scribbltests",
    "shootout": "gbdev/GBEmulatorShootout",
    "turtle-tests": "Powerlated/TurtleTests/tree/master/src",
    "vibe_gb_tests": "vulcandth/vibe-gb-tests/tree/main/tests/ppu",
    "wilbertpol": "wilbertpol/mooneye-gb/tree/master/tests",
}

PROJECTS = {
    "ashiepaws": {
        "BullyGB": "Ashiepaws/BullyGB",
        "Strikethrough": "Ashiepaws/strikethrough.gb",
    },
    "cpp": {
        "Latch RTC": "CasualPokePlayer/test-roms/tree/latch-rtc-test",
        "Invalid banks": "CasualPokePlayer/test-roms/tree/rtc-invalid-banks-test",
    },
    "mattcurrie": {
        "DMG Acid2": "mattcurrie/dmg-acid2",
        "CGB Acid2": "mattcurrie/cgb-acid2",
        "CGB Acid Hell": "mattcurrie/cgb-acid-hell",
    },
    "shootout": {
        "Sketchtests": "Ashiepaws/sketchtests",
        "RAM gate": "CasualPokePlayer/test-roms/tree/ramg-mbc3-test",
        "SGB extensions": "CasualPokePlayer/test-roms/tree/sgb-ext-test",
        "Little Things GB": "pinobatch/little-things-gb",
        "Whichboot": "nitro2k01/whichboot.gb",
        "MBC30": "ZoomTen/mbc30test",
        "SRAM128": "evie-calico/sram128",
        "TPP1": "aaaaaa123456789/tpp1",
        "GB Video Player": "LIJI32/GBVideoPlayer",
    },
}


def project_link(label, path):
    return (f'<a class="upstream" href="https://github.com/{path}">'
            f'{escape(label)}<span aria-hidden="true"> ↗</span></a>')


def project_list(key):
    if key not in PROJECTS:
        return ""
    links = "".join(project_link(label, path) for label, path in PROJECTS[key].items())
    group = f'<div class="upstreams">{links}</div>'
    if key == "shootout":
        return f"<details><summary>Individual projects</summary>{group}</details>"
    return group


# Each explanation belongs to one specific result. Require a review before
# publishing a new exception instead of silently dropping it from the list.
EXCEPTIONS = {
    "blargg::oam_bug/rom_singles/7-timing_effect.gb/dmg":
        "The sprite memory dump overwrites the running test before it can give a verdict.",
    "gbmicrotest::halt_op_dupe_delay.gb":
        "The divider reads $01 where this test expects $55.",
    "gbmicrotest::stat_write_glitch_l154_d.gb":
        "A pending vertical blank interrupt leaves $E1 in the interrupt flags. The test expects $E0.",
    "gbmicrotest::temp.gb":
        "This unfinished ROM has one no-op instruction and no way to signal a pass.",
}


@dataclass(frozen=True)
class Suite:
    key: str
    passed: int
    total: int


@dataclass(frozen=True)
class Report:
    passed: int
    total: int
    suites: list[Suite]
    exceptions: list[str]

    @property
    def percentage(self):
        return f"{self.passed / self.total:.1%}"


def parse(source):
    """Check summary and case rows before publishing a total."""
    summary = re.search(r"^\| ROM Test Suites \| (\d+) \| (\d+) \| 0 \| 0 \| (\d+) \|", source, re.M)
    if not summary:
        raise ValueError("Expected a complete ROM run including normally ignored tests")
    passed, failed, total = map(int, summary.groups())
    section = source.split("\n### ROM Test Suites\n", 1)[1].split("\n### ", 1)[0]
    suites, exceptions, cases = [], [], set()
    for block in section.split("\n#### ")[1:]:
        title = re.match(r"([\w-]+) \((\d+)/(\d+) passing,", block)
        if (not title or title[1] not in SUITES or title[1] not in SOURCE.keys() | PROJECTS.keys()
                or any(s.key == title[1] for s in suites)):
            raise ValueError(f"Review the ROM suite {block.splitlines()[0]}")
        key = title[1]
        rows = re.findall(r"^\| `([^`]+)` \| (✅ Pass|❌ Fail) \|", block, re.M)
        count = sum(result == "✅ Pass" for _, result in rows)
        if not rows or (count, len(rows)) != (int(title[2]), int(title[3])):
            raise ValueError(f"Case totals disagree for {key}")
        for name, result in rows:
            if not name.startswith(key + "::") or name in cases:
                raise ValueError(f"Unexpected or duplicate case {name}")
            cases.add(name)
            if result == "❌ Fail":
                if name not in EXCEPTIONS:
                    raise ValueError(f"Write a short explanation for {name}")
                exceptions.append(name)
        suites.append(Suite(key, count, len(rows)))
    if (len(cases), sum(s.passed for s in suites), len(exceptions)) != (total, passed, failed):
        raise ValueError("ROM summary disagrees with suite rows")
    return Report(passed, total, sorted(suites, key=lambda s: -s.total), exceptions)


def load(repo: Path):
    return parse((repo / "TEST_STATUS.md").read_text(encoding="utf-8"))


def table_row(suite):
    name, description = SUITES[suite.key]
    heading = project_link(name, SOURCE[suite.key]) if suite.key in SOURCE else escape(name)
    score = f"{suite.passed:,} / {suite.total:,}"
    if suite.passed != suite.total:
        score = f'<a href="#exceptions" aria-label="{name}, {score} passed. See exceptions">{score}</a>'
    return f"""<tr>
            <th scope="row">{heading}</th>
            <td>{score}</td>
            <td>{escape(description)}{project_list(suite.key)}</td>
          </tr>"""


def page(report):
    rows = "\n          ".join(table_row(suite) for suite in report.suites)
    exceptions = ""
    if report.exceptions:
        items = []
        for key in report.exceptions:
            suite, case = key.split("::", 1)
            name = SUITES[suite][0]
            items.append(f'<li><strong>{name}</strong> <code>{escape(case)}</code><p>{escape(EXCEPTIONS[key])}</p></li>')
        exceptions = f"""
      <section id="exceptions">
        <h2>What didn’t pass?</h2>
        <p>All {len(items)} cases count against the total, including tests that never reach a verdict.</p>
        <ul>{"".join(items)}</ul>
      </section>"""
    return f"""
    <article class="wrap results">
      <div class="report-heading">
        <div>
          <h1>Emulation accuracy</h1>
          <p>Test ROMs are small programs that check how an emulator behaves. They can catch a timer firing too early, a missing sprite or even a single pixel drawn in the wrong color.</p>
        </div>
        <div class="score">
          <strong>{report.percentage}</strong>
          <p>{report.passed:,} of {report.total:,} ROM test cases passed</p>
        </div>
      </div>
      <section id="suites">
        <h2>Results by test suite</h2>
        <p>Across {len(report.suites)} suites, a ROM tested on multiple Game Boy models can count more than once. The pass rate covers these checks. It can’t predict how many games will play perfectly.</p>
        <p>Follow a suite or project name to its source code. Shootout links to the test runner and lists individual projects below it.</p>
        <div class="suite-table">
          <table aria-label="ROM tests by suite">
          <thead><tr><th scope="col">Suite</th><th scope="col">Passed / total</th><th scope="col">What it checks</th></tr></thead>
          <tbody>
          {rows}
          </tbody>
          </table>
        </div>
      </section>{exceptions}
      <section>
        <h2>How the checks work</h2>
        <p>Some ROMs print a verdict, some leave values in memory or CPU registers, and others draw a picture. For example, the Scribbltests scrolling checks compare an entire frame with a reference image.</p>
        <p>The figures come from the <a href="{REPO}/blob/main/TEST_STATUS.md#rom-test-suites">project’s ROM report</a>, including cases skipped in a normal test run. See <a href="{REPO}/blob/main/crates/vibe-emu-core/tests/rom_inventory.md">how the ROMs are checked</a> for the reference images, inputs and known limitations.</p>
        <p>Many people spent years studying the hardware and writing these tests. Their work also helps other emulators. <a href="../about/">Read the author’s note</a> on what these results mean for vibeEmu.</p>
        <div class="source">{arrow(f"{BUILD}#running-tests", "Run the tests")}{arrow(f"{REPO}/issues", "Report a game issue")}</div>
      </section>
    </article>"""

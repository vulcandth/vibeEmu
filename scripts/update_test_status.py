#!/usr/bin/env python3
"""
Update TEST_STATUS.md with the latest cargo test results (including ignored tests).
"""
from __future__ import annotations

import os
import re
import subprocess
import sys
from collections import Counter
from dataclasses import dataclass, field
from pathlib import Path
from typing import Dict, Iterable, List, Tuple

REPO_ROOT = Path(__file__).resolve().parents[1]
TEST_STATUS_FILE = REPO_ROOT / "TEST_STATUS.md"
TESTS_DIR = REPO_ROOT / "crates" / "vibe-emu-core" / "tests"

TEST_RESULT_RE = re.compile(
    r"^test\s+(?P<name>.+?)\s+\.\.\.\s+(?P<status>ok|FAILED|ignored|measured)(?:\s+\([^)]*\))?$"
)

STATUS_DISPLAY = {
    "passed": "✅ Pass",
    "failed": "❌ Fail",
    "ignored": "⚪ Ignored",
    "measured": "📏 Measured",
    "other": "❔ Unknown",
}

STATUS_ORDER = {"passed": 0, "failed": 1, "ignored": 2, "measured": 3, "other": 4}


@dataclass
class ModuleSummary:
    name: str
    tests: List[Tuple[str, str]] = field(default_factory=list)  # (test_name, status_key)
    counts: Counter = field(default_factory=Counter)

    def add(self, test_name: str, status_key: str) -> None:
        self.tests.append((test_name, status_key))
        self.counts[status_key] += 1

    @property
    def total(self) -> int:
        return sum(self.counts.values())

    @property
    def passed(self) -> int:
        return self.counts.get("passed", 0)

    @property
    def failed(self) -> int:
        return self.counts.get("failed", 0)

    @property
    def ignored(self) -> int:
        return self.counts.get("ignored", 0)

    @property
    def measured(self) -> int:
        return self.counts.get("measured", 0)

    @property
    def other(self) -> int:
        return self.counts.get("other", 0)

    @property
    def pass_percentage(self) -> float:
        total = self.total
        if total == 0:
            return 0.0
        return (self.passed / total) * 100.0


@dataclass
class CategorySummary:
    name: str
    modules: Dict[str, ModuleSummary] = field(default_factory=dict)

    def add(self, module_name: str, test_name: str, status_key: str) -> None:
        module = self.modules.setdefault(module_name, ModuleSummary(module_name))
        module.add(test_name, status_key)

    @property
    def counts(self) -> Counter:
        total = Counter()
        for module in self.modules.values():
            total.update(module.counts)
        return total

    @property
    def total(self) -> int:
        return sum(module.total for module in self.modules.values())

    @property
    def pass_percentage(self) -> float:
        total = self.total
        if total == 0:
            return 0.0
        passed = sum(module.passed for module in self.modules.values())
        return (passed / total) * 100.0


# Cargo prints these headers before each test binary, including on Windows.
UNIT_HEADER = re.compile(r"^Running unittests .+ \((?:.*[/\\])?([^/\\]+)-[a-f0-9]+(?:\.exe)?\)$")
INTEGRATION_HEADER = re.compile(r"^Running tests[/\\]([^/\\]+)\.rs \(")


def run_command(cmd: List[str]) -> Tuple[int, List[str]]:
    print(f"\n=== Running: {' '.join(cmd)} ===")
    sys.stdout.flush()

    output_lines: List[str] = []
    process = subprocess.Popen(
        cmd,
        cwd=REPO_ROOT,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        bufsize=1,
    )

    assert process.stdout is not None
    for line in process.stdout:
        print(line, end="")
        output_lines.append(line)
    return_code = process.wait()
    return return_code, output_lines


def normalize_status(raw_status: str) -> str:
    status = raw_status.strip().upper()
    if status == "OK":
        return "passed"
    if status == "FAILED":
        return "failed"
    if status == "IGNORED":
        return "ignored"
    if status == "MEASURED":
        return "measured"
    return "other"


def collect_test_results(output: Iterable[str]) -> Dict[Tuple[str, str], str]:
    results = {}
    target = None
    for raw_line in output:
        line = raw_line.strip()
        if match := UNIT_HEADER.match(line):
            target = f"unit/{match[1]}"
        elif match := INTEGRATION_HEADER.match(line):
            target = match[1]
        elif line.startswith("Doc-tests "):
            target = f"doc/{line.split()[1]}"
        elif match := TEST_RESULT_RE.match(line):
            if target is None:
                raise ValueError(f"Cargo test result before a target header: {line}")
            key = (target, match["name"].strip())
            result = normalize_status(match["status"])
            if results.setdefault(key, result) != result:
                raise ValueError(f"Conflicting results for {key}")
    return results


def categorize_tests(
    tests: Dict[Tuple[str, str], str],
) -> Dict[str, CategorySummary]:
    categories = {name: CategorySummary(name) for name in
                  ("ROM Test Suites", "Integration Tests", "Unit Tests", "Doc Tests")}
    for (hint, full_name), status_key in tests.items():
        module = full_name.split("::", 1)[0]
        if hint.startswith("doc/"):
            category = "Doc Tests"
            module = full_name.split(" - ", 1)[0]
        elif hint.startswith("unit/") and full_name.startswith("hardware_tests::"):
            category = "Integration Tests"
            module = full_name.split("::")[1]
        elif hint.startswith("unit/"):
            category = "Unit Tests"
            module = f"{hint[5:]} / {module}"
        elif hint in ("roms", "rom_catalog"):
            category = "ROM Test Suites"
        else:
            category = "Integration Tests"
        categories[category].add(module, full_name, status_key)

    # Remove empty categories to avoid clutter
    return {name: cat for name, cat in categories.items() if cat.modules}


def build_summary_table(categories: Dict[str, CategorySummary]) -> str:
    headers = ["Category", "Passed", "Failed", "Ignored", "Measured", "Total", "Pass %"]
    lines = ["| " + " | ".join(headers) + " |", "| " + " | ".join(["---"] * len(headers)) + " |"]

    overall_counts = Counter()
    for category_name, category in categories.items():
        counts = category.counts
        total = category.total
        overall_counts.update(counts)
        row = [
            category_name,
            str(counts.get("passed", 0)),
            str(counts.get("failed", 0)),
            str(counts.get("ignored", 0)),
            str(counts.get("measured", 0)),
            str(total),
            f"{category.pass_percentage:.1f}%",
        ]
        lines.append("| " + " | ".join(row) + " |")

    overall_total = sum(overall_counts.values())
    if overall_total:
        overall_pass_pct = (overall_counts.get("passed", 0) / overall_total) * 100.0
    else:
        overall_pass_pct = 0.0
    overall_row = [
        "**Overall**",
        str(overall_counts.get("passed", 0)),
        str(overall_counts.get("failed", 0)),
        str(overall_counts.get("ignored", 0)),
        str(overall_counts.get("measured", 0)),
        str(overall_total),
        f"{overall_pass_pct:.1f}%",
    ]
    lines.append("| " + " | ".join(overall_row) + " |")
    return "\n".join(lines)


def rom_skip_reasons() -> Dict[str, str]:
    comments = {}
    for path in sorted((TESTS_DIR / "roms").glob("*/ignored.txt")):
        suite = path.parent.name
        for line in path.read_text(encoding="utf-8").splitlines():
            if not line.strip() or line.startswith("#"):
                continue
            name, reason = line.split(" # ", 1)
            key = name.replace("/", "::", 1) if suite == "bundled" else f"{suite}::{name}"
            comments[key] = reason
    return comments


def format_module_section(module: ModuleSummary, comments: Dict[str, str]) -> str:
    heading = f"#### {module.name} ({module.passed}/{module.total} passing, {module.pass_percentage:.1f}%)"
    lines = [heading, "", "| Test | Result | Comments |", "| --- | --- | --- |"]
    for test_name, status_key in sorted(module.tests, key=lambda item: (STATUS_ORDER.get(item[1], 99), item[0])):
        display = STATUS_DISPLAY.get(status_key, STATUS_DISPLAY["other"])
        comment = comments.get(test_name, "")
        lines.append(f"| `{test_name}` | {display} | {comment} |")
    lines.append("")
    return "\n".join(lines)


def build_category_sections(categories: Dict[str, CategorySummary], skips: Dict[str, str]) -> str:
    comments = {
        "daid::daid_ppu_scanline_bgp_gbc": "The published PNG matches late CGBs. The early CGB reference checks the different BGP sampling dot.",
        "mattcurrie::cgb_acid_hell::cgb_acid_hell": "CGB-D has its own reference frame. [Author’s hardware report](https://github.com/mattcurrie/cgb-acid-hell/issues/1).",
        "ashiepaws::bullygb_hacktix::bullygb_serial": "BullyGB v1.2 assumes one initial DIV per family. DMG0, CGB0 and SGB1/2 check the exact diagnostic after actual boot.",
        "mealybug::mbc_mbc3_rtc": "The ROM times a second as 1,048,576 M-cycles. SGB1 runs outside its 128-cycle tolerance.",
        **skips,
    }
    sections: List[str] = []
    for category_name, category in categories.items():
        sections.append(f"### {category_name}\n")
        for module_name in sorted(category.modules):
            module = category.modules[module_name]
            sections.append(format_module_section(module, comments if category_name == "ROM Test Suites" else {}))
        sections.append("")
    return "\n".join(sections).strip() + "\n"


def render_markdown(
    categories: Dict[str, CategorySummary],
    commands: List[List[str]],
    cargo_exit_code: int,
) -> str:
    skips = rom_skip_reasons()
    markdown_parts = [
        "# Test Status",
        "Generated by [update_test_status.py](scripts/update_test_status.py).",
    ]
    if any("--include-ignored" in cmd for cmd in commands):
        markdown_parts.append("This run includes ROM tests that `cargo test` skips by default.")
    markdown_parts.extend([
        "\n".join(f"- `{' '.join(cmd)}`" for cmd in commands),
        f"Cargo exited with code {cargo_exit_code}.",
        "## Overall Summary",
        build_summary_table(categories),
    ])
    failures = []
    for category in categories.values():
        for module in category.modules.values():
            for name, status in module.tests:
                if status == "failed":
                    reason = skips.get(name) if category.name == "ROM Test Suites" else None
                    failures.append(f"| `{name}` | {reason or '**Outside the ROM skip lists**'} |")
    if failures:
        markdown_parts.extend([
            "## Failures",
            "| Test | Reason in the suite’s `ignored.txt` |\n| --- | --- |\n" + "\n".join(sorted(failures)),
        ])
    markdown_parts.extend(["## Detailed Results", build_category_sections(categories, skips)])
    return "\n\n".join(markdown_parts)


def main() -> int:
    os.chdir(REPO_ROOT)
    command = ["cargo", "test", "--release", "--workspace", "--no-fail-fast", "--", "--include-ignored"]
    cargo_exit_code, output = run_command(command)
    results = collect_test_results(output)

    if not results or cargo_exit_code < 0 or (cargo_exit_code and "failed" not in results.values()):
        print("Cargo did not produce a complete test run. Keeping the existing report.", file=sys.stderr)
        return 1

    categories = categorize_tests(results)
    markdown = render_markdown(
        categories,
        [command],
        cargo_exit_code,
    )
    TEST_STATUS_FILE.write_text(markdown, encoding="utf-8")
    print(f"\nUpdated {TEST_STATUS_FILE.relative_to(REPO_ROOT)}")
    if cargo_exit_code != 0:
        print(
            "Note: one or more test commands exited with a non-zero status.",
            file=sys.stderr,
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())

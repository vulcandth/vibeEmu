#!/usr/bin/env bash
# Run the core's debug contracts and a small set of existing ROM tests.
set -euo pipefail
cd "$(dirname "$0")/.."

contracts=(cargo test)
roms=(cargo test)
case "$*" in
    --coverage)
        cargo llvm-cov clean --workspace
        # Inlining can give the same method different coverage maps across
        # test binaries. LLVM then loses hits depending on their input order.
        cov=(env CARGO_PROFILE_TEST_OPT_LEVEL=0 cargo llvm-cov --all-features)
        contracts=("${cov[@]}" --no-report)
        roms=("${cov[@]}" --no-clean --lcov --output-path lcov.info)
        ;;
    "") ;;
    *) echo "Usage: $0 [--coverage]" >&2; exit 2 ;;
esac
core=(--locked -p vibe-emu-core)

# Consumers must be able to build the core using only the standard library.
# Include optional and target-specific dependencies, even on other hosts.
tree=$(cargo tree "${core[@]}" --all-features --target all --edges normal,build --depth 1)
if [[ "$tree" == *$'\n'* ]]; then
    printf 'Only dev-dependencies are allowed in vibe-emu-core. Found\n%s\n' "$tree" >&2
    exit 1
fi

"${contracts[@]}" "${core[@]}" --lib --test integration --test public_api

# Each name belongs to the normal 'roms' harness. Keep cases that check an
# observable result (serial output, a screenshot, registers, or cartridge RAM).
cases=(
    blargg::instr_timing::instr_timing
    blargg::cpu_instrs::cpu_instrs_02_interrupts
    mealybug::ppu_m3_bgp_change_cgb_c
    same_suite::same_suite__apu__channel_3__channel_3_wave_ram_dac_on_rw_gb
    same_suite::same_suite__dma__hdma_lcd_off_gb
    same_suite::same_suite__sgb__command_mlt_req_gb
    shootout::ramg_mbc3
)
log=$(mktemp)
trap 'rm -f "$log"' EXIT
"${roms[@]}" "${core[@]}" --test roms -- --exact --color never "${cases[@]}" | tee "$log"
# libtest exits successfully when a renamed or ignored test doesn't run.
if ! grep -Fq "test result: ok. ${#cases[@]} passed; 0 failed; 0 ignored;" "$log"; then
    echo "Expected all ${#cases[@]} core ROM smoke tests to pass." >&2
    exit 1
fi

# Stable coverage does not run doctests. Exercise the packaged examples in
# the default debug profile on both Linux and Windows.
cargo test "${core[@]}" --doc

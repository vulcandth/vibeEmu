#!/usr/bin/env bash
set -euo pipefail
repo_root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$repo_root"
export DEVKITPRO="${DEVKITPRO:-$repo_root/target/3ds-tools/sdk/opt/devkitpro}"
export DEVKITARM="${DEVKITARM:-$DEVKITPRO/devkitARM}"
export PATH="$DEVKITARM/bin:$DEVKITPRO/tools/bin:$repo_root/target/3ds-tools/cargo/bin:$PATH"
export LIBCLANG_PATH="${LIBCLANG_PATH:-/usr/lib/llvm-18/lib}"
if [[ -d "$repo_root/target/3ds-tools/clang/usr/lib/llvm-18/lib/clang/18" ]]; then
    export BINDGEN_EXTRA_CLANG_ARGS="-resource-dir $repo_root/target/3ds-tools/clang/usr/lib/llvm-18/lib/clang/18"
fi
export VIBE3DS_ROM="$(realpath "${1:-polishedcrystal-debug-3.2.3.gbc}")"
python3 - <<'PY'
import hashlib,json,os,subprocess
from pathlib import Path
p=Path('target/3ds-run/config.json')
config=json.loads(p.read_text())
h=hashlib.sha256()
sources = [*Path('platform/3ds').rglob('*'), *Path('crates/vibe-emu-core/src').rglob('*'), *Path('crates/vibe-emu-link').rglob('*'), Path('crates/vibe-emu-core/Cargo.toml'), Path('scripts/build_3ds_benchmark.sh')]
for source in sorted(sources):
    if source.is_file() and 'target' not in source.parts:
        h.update(str(source).encode());h.update(source.read_bytes())
config['build']=subprocess.check_output(['git','rev-parse','--short=12','HEAD'],text=True).strip()+'-'+h.hexdigest()[:12]
config['rom_sha256']=hashlib.sha256(Path(os.environ['VIBE3DS_ROM']).read_bytes()).hexdigest()
p.write_text(json.dumps(config,indent=2)+'\n')
PY
export VIBE3DS_SERVER="$(python3 -c 'import json;print(json.load(open("target/3ds-run/config.json"))["server"])')"
export VIBE3DS_TOKEN="$(python3 -c 'import json;print(json.load(open("target/3ds-run/config.json"))["token"])')"
export VIBE3DS_BUILD="$(python3 -c 'import json;print(json.load(open("target/3ds-run/config.json"))["build"])')"
(cd platform/3ds && cargo +nightly 3ds clippy --release --locked -- -D warnings && cargo +nightly 3ds build --release --locked)
artifact_dir="$repo_root/platform/3ds/target/armv6k-nintendo-3ds/release"
"$repo_root/target/3ds-tools/bin/makerom" -f cia -rsf platform/3ds/benchmark.rsf \
    -elf "$artifact_dir/vibe-emu-3ds.elf" -icon "$artifact_dir/vibe-emu-3ds.smdh" \
    -o target/3ds-run/benchmark.cia.tmp
mv target/3ds-run/benchmark.cia.tmp target/3ds-run/benchmark.cia
python3 - <<'PY'
import hashlib,json,subprocess,shutil
from pathlib import Path
root=Path('target/3ds-run'); config=json.loads((root/'config.json').read_text())
artifacts={}
artifact_dir=Path('platform/3ds/target/armv6k-nintendo-3ds/release')
paths=[root/'benchmark.cia',Path('platform/3ds/Cargo.lock'),*[artifact_dir/name for name in ('vibe-emu-3ds.elf','vibe-emu-3ds.3dsx','vibe-emu-3ds.smdh','launcher.elf','launcher.3dsx')]]
for p in paths:
    artifacts[p.name]={'sha256':hashlib.sha256(p.read_bytes()).hexdigest(),'bytes':p.stat().st_size}
manifest={'build':config['build'],'rom_sha256':config['rom_sha256'],'artifacts':artifacts,
          'rustc':subprocess.check_output(['rustc','+nightly','-Vv'],text=True),
          'title_id':'000400000F1BE000','audio':'48kHz exact generated/hashed; NDSP playback in managed vblank mode',
          'sdk':json.loads(Path('target/3ds-tools/sdk/sdk-receipt.json').read_text())}
sources=[*Path('platform/3ds/src').rglob('*'), *Path('platform/3ds/assets').rglob('*'), *Path('crates/vibe-emu-core/src').rglob('*'), *Path('crates/vibe-emu-link').rglob('*'), Path('crates/vibe-emu-core/Cargo.toml'), Path('scripts/build_3ds_benchmark.sh'), Path('platform/3ds/build.rs'),Path('platform/3ds/Cargo.toml'),Path('platform/3ds/Cargo.lock')]
manifest['source_files']={str(p):hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(sources) if p.is_file()}
(root/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
# Preserve symbols alongside exact executable identities before another build.
archive=root/'builds'/artifacts['vibe-emu-3ds.3dsx']['sha256']
archive.mkdir(parents=True,exist_ok=True)
for p in [*paths,root/'manifest.json']:
    shutil.copyfile(p,archive/p.name)
print('Build:',config['build']);print('CIA SHA-256:',artifacts['benchmark.cia']['sha256'])
PY

#!/usr/bin/env python3
"""Extract the official Linux x86-64 devkitARM SDK without root or Docker.

The image manifest and every downloaded layer are SHA-256 verified. Only
opt/devkitpro is extracted; no image commands or package scripts are executed.
"""
import argparse
import hashlib
import json
from pathlib import Path
import platform
import shutil
import tarfile
import urllib.request

IMAGE = 'devkitpro/devkitarm'
MANIFEST = 'sha256:15b79ce75822c289538d8153da5fa7aafe5e6adc32ad8a575a197beca0f0761b'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, default=Path('target/3ds-tools/sdk'))
    args = parser.parse_args()
    if platform.system() != 'Linux' or platform.machine() != 'x86_64':
        parser.error('This pinned SDK image is for Linux x86-64.')
    root = args.output.resolve()
    cache = root / 'downloads'
    cache.mkdir(parents=True, exist_ok=True)
    token_url = f'https://auth.docker.io/token?service=registry.docker.io&scope=repository:{IMAGE}:pull'
    with urllib.request.urlopen(token_url, timeout=60) as response:
        token = json.load(response)['token']
    headers = {'Authorization': f'Bearer {token}', 'Accept': 'application/vnd.oci.image.manifest.v1+json'}

    def download(kind, digest):
        path = cache / digest.split(':')[1]
        if path.exists():
            with path.open('rb') as cached:
                if hashlib.file_digest(cached, 'sha256').hexdigest() == digest.split(':')[1]:
                    return path
        request = urllib.request.Request(f'https://registry-1.docker.io/v2/{IMAGE}/{kind}/{digest}', headers=headers)
        temporary = path.with_suffix('.part')
        checksum = hashlib.sha256()
        with urllib.request.urlopen(request, timeout=120) as source, temporary.open('wb') as destination:
            while chunk := source.read(1024 * 1024):
                checksum.update(chunk)
                destination.write(chunk)
        if checksum.hexdigest() != digest.split(':')[1]:
            temporary.unlink()
            raise RuntimeError(f'Checksum mismatch: {digest}')
        temporary.replace(path)
        return path

    manifest = json.loads(download('manifests', MANIFEST).read_text())
    for layer in manifest['layers']:
        print(f"Verifying layer {layer['digest']} ({layer['size'] // 1048576} MiB)", flush=True)
        archive = download('blobs', layer['digest'])
        with tarfile.open(archive, 'r:gz') as tar:
            members = []
            for member in tar:
                if member.name == 'opt/devkitpro' or member.name.startswith('opt/devkitpro/'):
                    if Path(member.name).name.startswith('.wh.'):
                        relative = Path(member.name)
                        victim = root / relative.parent / relative.name.removeprefix('.wh.')
                        if relative.name == '.wh..wh..opq':
                            victim = root / relative.parent
                        if not victim.resolve().is_relative_to(root / 'opt/devkitpro'):
                            raise RuntimeError('Unsafe SDK overlay path')
                        if victim.is_dir() and not victim.is_symlink():
                            shutil.rmtree(victim)
                        else:
                            victim.unlink(missing_ok=True)
                        continue
                    members.append(member)
            tar.extractall(root, members=members, filter='data')
            print(f'Extracted {len(members)} SDK entries', flush=True)
    (root / 'sdk-receipt.json').write_text(json.dumps({'image': IMAGE, 'manifest': MANIFEST, 'layers': manifest['layers']}, indent=2)+'\n')
    print(f'DEVKITPRO={root / "opt/devkitpro"}')
    print(f'DEVKITARM={root / "opt/devkitpro/devkitARM"}')


if __name__ == '__main__':
    main()

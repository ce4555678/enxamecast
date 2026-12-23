#!/usr/bin/env python3
"""Downloads the FFmpeg that ships inside the Windows installers and the .AppImage.

    python3 scripts/ffmpeg.py              for the system it runs on
    python3 scripts/ffmpeg.py windows      for the given system (windows or linux)

The files go to src-tauri/ffmpeg/<system>/, and src-tauri/ffmpeg-<system>.conf.json
puts them in the installer:

    cargo tauri build --config src-tauri/ffmpeg-linux.conf.json

The .deb and the .rpm do not include it: they use the distribution's FFmpeg.

To update, change TAG, VERSION and the names and SHA-256 in BUILDS. Use the last build
of a month: BtbN keeps those for two years, and the daily ones for only 14 days.
"""
import hashlib
import shutil
import subprocess
import sys
import tarfile
import urllib.request
import zipfile
from pathlib import Path, PurePosixPath

DEST = Path(__file__).resolve().parent.parent / "src-tauri" / "ffmpeg"
REPO = "https://github.com/BtbN/FFmpeg-Builds"
TAG = "autobuild-2026-11-30-12-45"
VERSION = "n8.1.3-1018-g945159fc5b"
COMMIT = VERSION.rsplit("-g", 1)[1]
# GPL builds, because of libx264. On Windows, the one with DLLs: ffmpeg and ffprobe
# share them, and the installer is smaller.
BUILDS = {
    "windows": (f"ffmpeg-{VERSION}-win64-gpl-shared-8.1.zip",
                "c857d67074b27ebbe31f22aaffea840dbf471d199c141b7fa89f1f18c28c4022"),
    "linux": (f"ffmpeg-{VERSION}-linux64-gpl-8.1.tar.xz",
              "3bd3f0fbc19de29dc1ab395ca8539cd4f202d6a95be6a7ff7a8e2ddb966f92da"),
}

SOURCE = f"""FFmpeg {VERSION}

O Enxamecast executa o FFmpeg como um programa separado. O FFmpeg e as bibliotecas
desta compilação estão sob a GPL versão 3 (LICENSE.txt), sem modificações nossas.
Enxamecast runs FFmpeg as a separate program. FFmpeg and the libraries in this build
are under the GPL version 3 (LICENSE.txt), not modified by us.

Código-fonte / Source code:
    https://github.com/FFmpeg/FFmpeg/tree/{COMMIT}
Receita da compilação e bibliotecas / Build scripts and libraries:
    {REPO}/tree/{TAG}
Binários originais / Original binaries:
    {REPO}/releases/tag/{TAG}
"""


def wanted(name, system):
    """Name to save the file under, or None if it does not go in the installer."""
    path = PurePosixPath(name)
    if path.name == "LICENSE.txt" and len(path.parts) == 2:
        return path.name
    if len(path.parts) != 3 or path.parts[1] != "bin":
        return None
    if system == "windows":
        keep = path.name in ("ffmpeg.exe", "ffprobe.exe") or path.suffix == ".dll"
    else:
        keep = path.name in ("ffmpeg", "ffprobe")
    return path.name if keep else None


def extract(archive, out, system):
    """Writes only the wanted files, always directly inside `out`."""
    if system == "windows":
        with zipfile.ZipFile(archive) as z:
            for info in z.infolist():
                name = wanted(info.filename, system)
                if name and not info.is_dir():
                    with z.open(info) as src, open(out / name, "wb") as dst:
                        shutil.copyfileobj(src, dst)
    else:
        with tarfile.open(archive) as t:
            for member in t:
                name = wanted(member.name, system)
                if name and member.isfile():
                    with t.extractfile(member) as src, open(out / name, "wb") as dst:
                        shutil.copyfileobj(src, dst)
                    (out / name).chmod(0o644 if name == "LICENSE.txt" else 0o755)


def download(url, path, sha256):
    digest = hashlib.sha256()
    with urllib.request.urlopen(url, timeout=60) as src, open(path, "wb") as dst:
        while chunk := src.read(1 << 20):
            digest.update(chunk)
            dst.write(chunk)
    if digest.hexdigest() != sha256:
        sys.exit(f"SHA-256 inesperado em {url}: {digest.hexdigest()}")


def check(out, system):
    """The files are there and, on the same system, they run and have libx264."""
    exe = ".exe" if system == "windows" else ""
    ffmpeg, ffprobe = out / f"ffmpeg{exe}", out / f"ffprobe{exe}"
    for f in (ffmpeg, ffprobe, out / "LICENSE.txt"):
        if not f.is_file():
            sys.exit(f"{f.name} não veio no pacote do FFmpeg")
    if system == host():
        subprocess.run([ffprobe, "-version"], check=True, stdout=subprocess.DEVNULL)
        encoders = subprocess.run([ffmpeg, "-hide_banner", "-encoders"], check=True,
                                  stdout=subprocess.PIPE, text=True).stdout
        if "libx264" not in encoders:
            sys.exit("Este FFmpeg não tem o libx264")


def host():
    return "windows" if sys.platform == "win32" else "linux"


def main():
    system = sys.argv[1] if len(sys.argv) > 1 else host()
    if system not in BUILDS:
        sys.exit(__doc__)
    name, sha256 = BUILDS[system]
    out = DEST / system
    # Written last: if it is there, the folder is complete.
    source = out / "SOURCE.txt"
    if source.is_file() and source.read_text(encoding="utf-8") == SOURCE:
        print(f"{out} já está pronto ({VERSION}).")
        return
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    archive = DEST / name
    try:
        print(f"Baixando {name}...", flush=True)
        download(f"{REPO}/releases/download/{TAG}/{name}", archive, sha256)
        extract(archive, out, system)
    finally:
        archive.unlink(missing_ok=True)
    check(out, system)
    source.write_text(SOURCE, encoding="utf-8", newline="\n")
    size = sum(f.stat().st_size for f in out.iterdir()) / 1e6
    print(f"{out}: {len(list(out.iterdir()))} arquivos, {size:.0f} MB")


if __name__ == "__main__":
    main()

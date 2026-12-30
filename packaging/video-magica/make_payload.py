"""Build the deterministic runtime payload archive for Video Magica.

The archive contains:
  ffmpeg/    bundled FFmpeg shared build (ffmpeg.exe, ffprobe.exe, DLLs, LICENSE.txt)
  data/      Laterna Magica data tree (profiles, i18n, ICC, LUTs, presets, licenses)
  licenses/  project GPL license and third-party notices

Usage: python make_payload.py <repo_root> <output_zip>
"""

import sys
import time
import zipfile
from pathlib import Path


def add_tree(zf, source_root: Path, arc_prefix: str, files):
    for path in sorted(source_root.rglob("*")):
        if not path.is_file():
            continue
        rel = path.relative_to(source_root).as_posix()
        arc = f"{arc_prefix}/{rel}" if arc_prefix else rel
        files.append((path, arc))


def main() -> int:
    if len(sys.argv) != 3:
        print("usage: make_payload.py <repo_root> <output_zip>", file=sys.stderr)
        return 2
    repo = Path(sys.argv[1]).resolve()
    out = Path(sys.argv[2]).resolve()
    ffmpeg = repo / "packaging" / "video-magica" / "ffmpeg"
    data = repo / "data"
    for required in [
        ffmpeg / "ffmpeg.exe",
        ffmpeg / "ffprobe.exe",
        data / "profiles",
        data / "i18n",
    ]:
        if not required.exists():
            print(f"missing required payload input: {required}", file=sys.stderr)
            return 1

    files = []
    add_tree(
        None,
        ffmpeg,
        "ffmpeg",
        files,
    )
    add_tree(None, data, "data", files)
    if (repo / "LICENSE").is_file():
        files.append((repo / "LICENSE", "licenses/LATERNA_MAGICA_GPL-3.0.txt"))
    if (repo / "THIRD_PARTY_NOTICES.md").is_file():
        files.append((repo / "THIRD_PARTY_NOTICES.md", "licenses/THIRD_PARTY_NOTICES.md"))

    out.parent.mkdir(parents=True, exist_ok=True)
    tmp = out.with_suffix(out.suffix + ".tmp")
    started = time.time()
    raw_bytes = sum(path.stat().st_size for path, _ in files)
    with zipfile.ZipFile(tmp, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as zf:
        for path, arc in files:
            # Fixed timestamp -> deterministic archive bytes for identical inputs.
            info = zipfile.ZipInfo(arc, date_time=(2026, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o644 << 16
            with path.open("rb") as src, zf.open(info, "w", force_zip64=True) as dst:
                while True:
                    chunk = src.read(1024 * 1024)
                    if not chunk:
                        break
                    dst.write(chunk)
    tmp.replace(out)
    print(
        f"payload: {len(files)} files, {raw_bytes / (1024 * 1024):.1f} MiB raw, "
        f"{out.stat().st_size / (1024 * 1024):.1f} MiB zip, {time.time() - started:.1f}s -> {out}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

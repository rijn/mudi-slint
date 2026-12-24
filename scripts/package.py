"""Build a deterministic, gzip-wrapped opkg archive using only the standard library."""
import gzip
import hashlib
import io
from pathlib import Path
import re
import sys
import tarfile


def archive(files):
    buffer = io.BytesIO()
    with tarfile.open(fileobj=buffer, mode="w", format=tarfile.GNU_FORMAT) as tar:
        parents = {str(d) for name in files for d in Path(name).parents if str(d) != "."}
        for parent in sorted(parents):
            directory = tarfile.TarInfo("./" + parent + "/")
            directory.type = tarfile.DIRTYPE
            directory.mode = 0o755
            directory.mtime = 1767225600
            directory.uname = directory.gname = "root"
            tar.addfile(directory)
        for name, (payload, mode) in files.items():
            item = tarfile.TarInfo("./" + name)
            item.mode = mode
            item.mtime = 1767225600
            item.size = len(payload)
            item.uname = item.gname = "root"
            tar.addfile(item, io.BytesIO(payload))
    return gzip.compress(buffer.getvalue(), mtime=0)


binary = Path(sys.argv[1]).read_bytes()
if binary[:6] != b"\x7fELF\x02\x01" or binary[18:20] != b"\xb7\x00":
    raise SystemExit("Expected a little-endian ARM64 ELF")
version = re.search(r'^version = "([^"]+)"', Path("Cargo.toml").read_text(), re.M)[1]
arch = "aarch64_cortex-a53"
files = {
    "usr/bin/mudi-slint": (binary, 0o755),
    "usr/sbin/mudi-slint-mode": (Path("package/mudi-slint-mode").read_bytes(), 0o755),
    "usr/libexec/mudi-slint-watch": (Path("package/mudi-slint-watch").read_bytes(), 0o755),
    "etc/init.d/mudi-slint": (Path("package/mudi-slint.init").read_bytes(), 0o755),
    "etc/init.d/mudi-slint-keys": (Path("package/mudi-slint-keys.init").read_bytes(), 0o755),
    "usr/share/mudi-slint/MudiScreen-NOTICE": (Path("docs/upstream/NOTICE").read_bytes(), 0o644),
    "usr/share/mudi-slint/MudiScreen-LICENSE": (Path("docs/upstream/LICENSE").read_bytes(), 0o644),
    "usr/share/mudi-slint/dashboard-LICENSE": (Path("docs/dashboard-LICENSE").read_bytes(), 0o644),
}
metadata = f"""Package: mudi-slint
Version: {version}-1
Architecture: {arch}
Maintainer: rijn
Section: utils
Priority: optional
Installed-Size: {sum(len(content) for content, mode in files.values())}
Description: Rust and Slint touchscreen for GL-E5800. Activate with mudi-slint-mode.
"""
control = archive({
    "control": (metadata.encode(), 0o644),
    "postinst": (b"#!/bin/sh\nexit 0\n", 0o755),
    "prerm": (Path("package/prerm").read_bytes(), 0o755),
})
ipk = archive({
    "debian-binary": (b"2.0\n", 0o644),
    "control.tar.gz": (control, 0o644),
    "data.tar.gz": (archive(files), 0o644),
})
out = Path("dist") / f"mudi-slint_{version}-1_{arch}.ipk"
out.parent.mkdir(exist_ok=True)
out.write_bytes(ipk)
digest = hashlib.sha256(ipk).hexdigest()
out.with_suffix(".ipk.sha256").write_text(f"{digest}  {out.name}\n")
print(out, digest)

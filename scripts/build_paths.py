"""Keep local build directories out of the distributed router files."""
import os
from pathlib import Path


def prefixes():
    home = Path.home()
    roots = {
        "home": home,
        "tmp": os.environ.get("TMPDIR"),
        "rustup": os.environ.get("RUSTUP_HOME") or home / ".rustup",
        "cargo": os.environ.get("CARGO_HOME") or home / ".cargo",
        "source": Path.cwd(),
        "target": os.environ.get("CARGO_TARGET_DIR") or "target",
    }
    paths = {}
    for alias, root in roots.items():
        if not root:
            continue
        for path in (Path(root).absolute(), Path(root).resolve()):
            if path != path.parent:
                paths[str(path)] = alias
    # rustc uses the last matching prefix. Give nested directories priority.
    return sorted(paths.items(), key=lambda pair: (len(pair[0]), pair[0]))


def rustflags():
    # Cargo's encoded form preserves spaces in filenames and custom flags.
    sep = "\x1f"
    encoded = os.environ.get("CARGO_ENCODED_RUSTFLAGS")
    if encoded is None:
        target_flags = os.environ.get("CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS", "")
        flags = os.environ.get("RUSTFLAGS", target_flags).split()
    else:
        flags = encoded.split(sep) if encoded else []
    flags.extend(f"--remap-path-prefix={path}={alias}" for path, alias in prefixes())
    return sep.join(flags)


def check_paths(files):
    markers = [os.fsencode(path + os.sep) for path, _ in prefixes()]
    markers.extend([b"/Users/", b"/Volumes/", b"/home/", b"/private/var/folders/"])
    for name, (payload, _) in files.items():
        if any(marker in payload for marker in markers):
            raise SystemExit(f"Local build path detected in {name}. Rebuild with scripts/build.sh.")


if __name__ == "__main__":
    print(rustflags())

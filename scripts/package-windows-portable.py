"""Package a non-installing Windows x64 ZIP from a verified production PE.

The supplied executable hash must come from the verified build artifact or its
verified installer payload. This tool does not authenticate an arbitrary PE.
No directory from a build, extracted installer or user profile is copied.
"""
import argparse
import hashlib
import io
import json
import os
import re
import stat
import struct
import subprocess
import tempfile
import zipfile
from pathlib import Path

BUILTIN = {
    "LICENSE": "LICENSE.txt",
    "docs/THIRD_PARTY_NOTICES.md": "THIRD_PARTY_NOTICES.md",
    "src-tauri/icons/aph-document.ico": "aph-document.ico",
    "src-tauri/icons/aph-document.icns": "aph-document.icns",
}
READ_ME = """APIO GRAPH for Windows x64 - ZIP edition

Extract all files to a folder you can write to, then run apio-graph.exe.
Do not run it directly from inside the ZIP. It does not install APIO GRAPH,
create file associations, or create a Start menu entry.

Requires Microsoft Edge WebView2 Evergreen Runtime already installed.
If it is missing, use the APIO GRAPH offline installer edition, or install
the runtime from https://developer.microsoft.com/microsoft-edge/webview2/.

Projects are files that you choose where to save. Settings, WebView2 data,
and recovery are stored in the usual per-user app data locations, not in
the ZIP folder. Running another copy under the same Windows user can share
those locations; the ZIP does not make preferences travel between machines.

Verify the ZIP SHA-256 using the release checksum before extracting.
LICENSE.txt and THIRD_PARTY_NOTICES.md describe distribution licenses.
"""
RULES = {
    "Windows machine path": rb"(?i)[a-z]:[/\\](?:users|documents and settings|actions-runner|agent|ap154p?|workspaces|\.apiograph|_work|a|temp|tmp)(?:[/\\])",
    "Unix machine home path": rb"(?i)/(?:home|Users)/(?!build-user(?:/|$))[a-z0-9._-]+/",
    "credential marker": rb"-----BEGIN (?:RSA |EC |OPENSSH |DSA )?PRIVATE KEY-----|gh[pousr]_[A-Za-z0-9]{32,}|github_pat_[A-Za-z0-9_]{30,}|AKIA[A-Z0-9]{16}",
}
BAD_PARTS = {".git", ".github", ".env", "appdata", "profiles", "logs", "recovery", "node_modules"}
INSTALLER_ONLY = {
    "$PLUGINSDIR/LangDLL.dll", "$PLUGINSDIR/StartMenu.dll", "$PLUGINSDIR/System.dll",
    "$PLUGINSDIR/modern-wizard.bmp", "$PLUGINSDIR/nsDialogs.dll", "$PLUGINSDIR/nsis_tauri_utils.dll",
    "$TEMP/MicrosoftEdgeWebView2RuntimeInstaller.exe", "uninstall.exe",
}
VERSION = re.compile(r"\d+\.\d+\.\d+")


def digest(data):
    return hashlib.sha256(data).hexdigest()


def git(repo, *args):
    return subprocess.check_output(["git", "-C", str(repo), *args])


def source_files(repo, sha):
    tree = git(repo, "ls-tree", "-r", "-z", sha, "--", "docs/licenses")
    tracked = dict(BUILTIN)
    for entry in tree.rstrip(b"\0").split(b"\0"):
        info, raw_path = entry.split(b"\t", 1)
        mode, kind, _ = info.split()
        path = raw_path.decode("ascii")
        if mode not in (b"100644", b"100755") or kind != b"blob":
            raise ValueError("invalid tracked license entry")
        tracked[path] = path.removeprefix("docs/")
    out = {"README-PORTABLE.txt": READ_ME.encode()}
    for source, name in tracked.items():
        out[name] = git(repo, "show", f"{sha}:{source}")
    return out


def check_path(name):
    parts = name.split("/")
    if (not re.fullmatch(r"[a-zA-Z0-9_.+/-]+", name)
            or any(not p or p in (".", "..") or p.endswith(".")
                   or p.casefold() in BAD_PARTS
                   or re.fullmatch(r"(?i)(?:con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\..+)?", p)
                   for p in parts)
            or name.lower().endswith((".pdb", ".env", ".log", ".aph"))):
        raise ValueError("unsafe ZIP entry path")


def audit_content(entries):
    seen = set()
    for name, data in entries.items():
        check_path(name)
        if name.casefold() in seen:
            raise ValueError("case-colliding ZIP entry")
        seen.add(name.casefold())
        # Check ASCII and embedded UTF-16LE ASCII strings without echoing matches.
        wide = tuple(m[0][::2] for m in re.finditer(rb"(?:[\x20-\x7e]\x00){8,}", data))
        for category, pattern in RULES.items():
            if re.search(pattern, data) or any(re.search(pattern, x) for x in wide):
                raise ValueError(f"{category} detected in {name}; refusing ZIP")
        if name == "apio-graph.exe":
            for m in re.finditer(rb"(?i)\.pdb\x00", data):
                basename = data[data.rfind(b"\0", max(0, m.start()-512), m.start())+1:m.end()-1]
                if basename not in (b"apio_graph.pdb",b"apio-graph.pdb"):
                    raise ValueError("unexpected symbol reference in executable; refusing ZIP")


def verify_pe(exe, data, version, expected_hash):
    if digest(data) != expected_hash:
        raise ValueError("release executable SHA-256 mismatch")
    if len(data) < 64 or data[:2] != b"MZ":
        raise ValueError("not a Windows PE")
    offset, = struct.unpack_from("<I", data, 60)
    if data[offset:offset+6] != b"PE\0\0\x64\x86":
        raise ValueError("not an x64 Windows PE")
    # PowerShell is available on the Windows builder. No path goes into script text.
    result = subprocess.check_output(
        ["pwsh", "-NoProfile", "-NonInteractive", "-Command",
         "(Get-Item -LiteralPath $env:APIO_PE_VERIFY).VersionInfo.ProductVersion"],
        env={**os.environ, "APIO_PE_VERIFY": str(exe)}, text=True).strip()
    if result != version:
        raise ValueError("release executable product version mismatch")


def extract_installer(exe, expected_hash, sevenzip, files):
    if digest(exe.read_bytes()) != expected_hash:
        raise ValueError("installer SHA-256 mismatch")
    listing = subprocess.check_output(
        [str(sevenzip), "l", "-slt", "-sccUTF-8", str(exe)], encoding="utf-8-sig")
    header, body = listing.split("----------", 1)
    if "Type = Nsis" not in header:
        raise ValueError("not an NSIS archive")
    entries = [line[7:].replace(chr(92), "/") for line in body.splitlines() if line.startswith("Path = ")]
    expected = (set(files) - {"README-PORTABLE.txt"}) | {"apio-graph.exe"} | INSTALLER_ONLY
    if len(entries) != len(expected) or set(entries) != expected:
        raise ValueError("NSIS entries differ from the tracked-resource and installer-only allowlist")
    # Stream only the authenticated program PE; neither the installer nor any of its components run.
    return subprocess.check_output([str(sevenzip), "x", "-so", "-spd", str(exe), "apio-graph.exe"])


def archive(contents):
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for name, data in sorted(contents.items()):
            info = zipfile.ZipInfo(name, date_time=(2020, 1, 1, 0, 0, 0))
            info.external_attr = (stat.S_IFREG | 0o644) << 16
            z.writestr(info, data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
    payload = out.getvalue()
    with zipfile.ZipFile(io.BytesIO(payload)) as z:
        if z.namelist() != sorted(contents) or z.testzip() is not None:
            raise ValueError("ZIP directory or integrity mismatch")
        for item in z.infolist():
            check_path(item.filename)
            if not stat.S_ISREG(item.external_attr >> 16) or z.read(item) != contents[item.filename]:
                raise ValueError("ZIP content mismatch")
    return payload


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo", type=Path, default=Path.cwd())
    p.add_argument("--source-sha", required=True)
    source = p.add_mutually_exclusive_group(required=True)
    source.add_argument("--exe", type=Path)
    source.add_argument("--installer", type=Path)
    p.add_argument("--expected-exe-sha256")
    p.add_argument("--expected-installer-sha256")
    p.add_argument("--sevenzip", type=Path)
    p.add_argument("--output-dir", type=Path, required=True)
    args = p.parse_args()
    sha = args.source_sha.lower()
    wanted = ((args.expected_exe_sha256 if args.exe else args.expected_installer_sha256) or "").lower()
    if not re.fullmatch(r"[0-9a-f]{40}", sha) or not re.fullmatch(r"[0-9a-f]{64}", wanted):
        raise ValueError("supply full source commit and input artifact SHA-256")
    if args.installer and not args.sevenzip:
        raise ValueError("specify path to 7z.exe for extraction")
    if git(args.repo, "rev-parse", f"{sha}^{{commit}}").decode().strip() != sha:
        raise ValueError("source commit unavailable")
    version = json.loads(git(args.repo, "show", f"{sha}:package.json"))["version"]
    if not VERSION.fullmatch(version):
        raise ValueError("invalid release version")
    if json.loads(git(args.repo, "show", f"{sha}:src-tauri/tauri.conf.json"))["version"] != version:
        raise ValueError("source version mismatch")
    files = source_files(args.repo, sha)
    if args.exe:
        exe = args.exe.resolve(strict=True)
        data = exe.read_bytes()
        verify_pe(exe, data, version, wanted)
    else:
        data = extract_installer(args.installer.resolve(strict=True), wanted,
                                 args.sevenzip.resolve(strict=True), files)
        with tempfile.TemporaryDirectory(prefix="apio-pe-verification-") as scratch:
            exe = Path(scratch) / "apio-graph.exe"
            exe.write_bytes(data)
            verify_pe(exe, data, version, digest(data))
    files["apio-graph.exe"] = data
    audit_content(files)
    files["MANIFEST.json"] = (json.dumps({"version": version, "source_commit": sha,
        "files": {name: {"sha256": digest(data), "bytes": len(data)}
                  for name, data in sorted(files.items())}}, indent=2) + "\n").encode()
    payload = archive(files)
    args.output_dir.mkdir(parents=True, exist_ok=True)
    out = args.output_dir / f"APIO-GRAPH-{version}-windows-x64-portable.zip"
    with out.open("xb") as stream:
        stream.write(payload)
    print(f"{digest(payload)}  {out.name}")


if __name__ == "__main__":
    main()

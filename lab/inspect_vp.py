"""Read only the small fixtures produced by repro.ps1. No extraction or execution."""
from hashlib import sha256
from pathlib import Path
from struct import unpack_from
from zipfile import ZipFile
from xml.etree import ElementTree
import json
import sys


def require(condition, message):
    if not condition:
        raise ValueError(message)


def inventory(path):
    with ZipFile(path) as z:
        result = {i.filename: sha256(z.read(i)).hexdigest()
                  for i in z.infolist() if not i.is_dir()}
        require(len(result) == sum(not i.is_dir() for i in z.infolist()), "duplicate file")
        return result


def main(lab):
    out = lab / "out"
    assets = json.loads((out / "releases.win.json").read_text("utf-8-sig"))["Assets"]
    require(len(assets) == 3, "expected two full and one delta")
    for a in assets:
        name = a["FileName"]
        require(Path(name).name == name, "expected a file name")
        data = (out / name).read_bytes()
        require(len(data) == a["Size"] and sha256(data).hexdigest().upper() == a["SHA256"], name)
        print(name, len(data), "SHA256 OK")

    setup = (out / "FlupProbe-win-Setup.exe").read_bytes()
    magic = bytes.fromhex("94f0b17b6893e02937eb34ef53aae7d42b54f5707ef5d6f57854983e5e94ed7d")
    pos = setup.find(magic) - 16
    require(pos >= 0, "bundle descriptor missing")
    start, size = unpack_from("<qq", setup, pos)
    require(pos + 48 <= start and 0 < size <= len(setup) - start, "bad bounds")
    full = out / "FlupProbe-1.0.1-full.nupkg"
    require(setup[start:start+size] == full.read_bytes(), "different embedded package")
    print("setup", len(setup), "descriptor", pos, "offset", start, "size", size)
    expected = inventory(full)
    changed = "lib/app/测试 data.bin"
    require(expected[changed] == sha256((lab / "pub" / "测试 data.bin").read_bytes()).hexdigest(),
            "non-ASCII file content mismatch")
    require("lib/app/added.txt" in expected and "lib/app/gone.txt" not in expected, "wrong target")
    require(expected["FlupProbe.nuspec"] == expected["lib/app/sq.version"], "manifest mismatch")
    for name in ("rebuilt.nupkg", "native.nupkg"):
        path = lab / name
        actual = inventory(path)
        require(actual == expected, f"{name}: {actual.items() ^ expected.items()}")
        print(name, path.stat().st_size, "matching files", len(actual),
              "archive identical", path.read_bytes() == full.read_bytes())
        with ZipFile(full) as original, ZipFile(path) as result:
            for key in sorted(expected):
                before = original.getinfo(key).compress_size
                after = result.getinfo(key).compress_size
                if before != after:
                    print("compressed bytes", key, before, "->", after)
    with ZipFile(out / "FlupProbe-1.0.1-delta.nupkg") as z:
        require(z.getinfo(changed + ".zsdiff").file_size > 0, "expected non-ASCII Zstd patch")
        for i in z.infolist():
            print(ascii(i.filename), i.file_size)
    alt = lab / "nostub"
    with ZipFile(alt / full.name) as z:
        require(not any(name.endswith("_ExecutionStub.exe") for name in z.namelist()), "unexpected stub")
        require("lib/app/Squirrel.exe" in z.namelist(), "missing updater")
        xml = ElementTree.fromstring(z.read("lib/app/sq.version"))
        for key in ("releaseNotes", "releaseNotesHtml"):
            require("Offline release notes" in xml.findtext(".//{*}" + key, ""), key)
    portable = "FlupProbe-win-Portable.zip"
    require("FlupProbe.exe" in inventory(out / portable), "expected default stub")
    files = inventory(alt / portable)
    require("FlupProbe.exe" not in files and {"Update.exe", "current/Probe.exe"} <= files.keys(),
            "unexpected --noStub portable layout")
    print("Preview --noStub and both release note fields OK")


if __name__ == "__main__":
    main(Path(sys.argv[1]))

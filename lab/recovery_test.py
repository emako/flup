"""Crash model for flup. Only operates in private temporary directories.

'payload' is a fixture, 'ready' is a simulated health acknowledgement.
SHA-256 detects torn records here. It does not authenticate a publisher.
"""
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import json
import os
import subprocess
import sys
import unittest

OLD, NEW = "v1", "v2"
CRASH = 77


def encode(record):
    return json.dumps(record, sort_keys=True, separators=(",", ":")).encode("ascii")


def slot(root, seq):
    return root / f"state.{seq % 2}"


def digest(data):
    return sha256(data).hexdigest()


def valid_tree(root, version):
    if version not in (OLD, NEW):
        return False
    try:
        return (root / version / "payload").read_bytes() == version.encode()
    except FileNotFoundError:
        return False


def choose(root):
    records = []
    for index in range(2):
        try:
            raw = slot(root, index).read_bytes()
        except FileNotFoundError:
            continue
        try:
            envelope = json.loads(raw)
            r = envelope["state"]
            if (digest(encode(r)) == envelope["sum"] and r["seq"] % 2 == index
                    and r["phase"] in ("stable", "trial")
                    and (r["phase"] != "trial" or r["previous"] in (OLD, NEW))):
                records.append(r)
        except (ValueError, KeyError, TypeError):
            continue
    if not records:
        return "repair"
    latest = max(records, key=lambda r: r["seq"])
    # Fresh process holds the writer lock. A trial left by a dead writer is abandoned.
    if latest["phase"] == "stable" and valid_tree(root, latest["active"]):
        return latest["active"]
    previous = latest["previous"]
    if valid_tree(root, previous):
        return previous
    return "repair"


def persist(root, seq, phase, active, previous, fault=None):
    r = dict(seq=seq, phase=phase, active=active, previous=previous)
    raw = encode(dict(state=r, sum=digest(encode(r))))
    with slot(root, seq).open("wb") as stream:
        if fault == "open":
            os._exit(CRASH)
        stream.write(raw[:len(raw) // 2] if fault == "half" else raw)
        stream.flush()
        os.fsync(stream.fileno())
        if fault in ("half", "flush"):
            os._exit(CRASH)


def publish(root, cut):
    def checkpoint(label):
        if cut == label:
            os._exit(CRASH)

    stage = root / "stage"
    stage.mkdir()
    checkpoint("mkdir")
    (stage / "payload").write_text(NEW, encoding="ascii")
    checkpoint("extract")
    stage.rename(root / NEW)
    if not valid_tree(root, NEW):
        raise ValueError("invalid fixture")
    checkpoint("sealed")
    persist(root, 2, "trial", NEW, OLD, cut.removeprefix("trial.") if cut.startswith("trial.") else None)
    checkpoint("spawn")
    checkpoint("ready")
    persist(root, 3, "stable", NEW, OLD, cut.removeprefix("commit.") if cut.startswith("commit.") else None)
    checkpoint("shell")


class RecoveryTests(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory(prefix="flup-test-")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        (self.root / OLD).mkdir()
        (self.root / OLD / "payload").write_text(OLD, encoding="ascii")
        persist(self.root, 1, "stable", OLD, None)

    def test_corrupt_committed_tree(self):
        publish(self.root, "none")
        self.assertEqual(choose(self.root), NEW)
        (self.root / NEW / "payload").write_text("bad", encoding="ascii")
        self.assertEqual(choose(self.root), OLD)
        (self.root / OLD / "payload").unlink()
        self.assertEqual(choose(self.root), "repair")

    def test_bad_checksums(self):
        publish(self.root, "none")
        for seq, expected in ((3, OLD), (2, "repair")):
            path = slot(self.root, seq)
            obj = json.loads(path.read_bytes())
            obj["sum"] = "0" * 64
            path.write_bytes(encode(obj))
            self.assertEqual(choose(self.root), expected)

    def test_directory_gap(self):
        current = self.root / "current"
        (self.root / OLD).rename(current)
        current.rename(self.root / "backup")
        self.assertFalse(current.exists())
        self.assertTrue((self.root / "backup" / "payload").exists())


def crash_case(cut):
    def test(self):
        proc = subprocess.run([sys.executable, __file__, "--worker", str(self.root), cut],
                              timeout=10, check=False)
        self.assertEqual(proc.returncode, CRASH)
        expected = NEW if cut in ("commit.flush", "shell") else OLD
        self.assertEqual(choose(self.root), expected)
        self.assertEqual(choose(self.root), expected)
    return test


for point in ("mkdir", "extract", "sealed", "trial.open", "trial.half", "trial.flush",
              "spawn", "ready", "commit.open", "commit.half", "commit.flush", "shell"):
    setattr(RecoveryTests, "test_" + point.replace(".", "_"), crash_case(point))


if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] == "--worker":
        publish(Path(sys.argv[2]), sys.argv[3])
        sys.exit(1)
    unittest.main(verbosity=2)

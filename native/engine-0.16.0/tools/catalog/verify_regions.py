"""Check regional recognition, metadata preservation and item edits using a decoded GTA VI export.

Usage: python verify_regions.py PATH_TO_CLI DECODED_EXPORT.zip [MORE_EXPORTS.zip ...]
Synthetic title IDs are used only on temporary copies. Supply actual regional saves to check game layouts.
"""
import hashlib
import json
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path


def run(cli, *args, should_pass=True):
    proc = subprocess.run([cli, *args], capture_output=True, text=True)
    if should_pass:
        if proc.returncode:
            raise RuntimeError(proc.stderr)
        return json.loads(proc.stdout)
    if not proc.returncode:
        raise AssertionError("An intentionally incompatible input was accepted")


def alternate(source, target, original_id, test_id, scenario):
    with zipfile.ZipFile(source) as before, zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as after:
        for name in before.namelist():
            raw = before.read(name)
            if name.endswith("/chives.json"):
                if scenario == "sfo_only":
                    continue
                metadata = json.loads(raw)
                metadata["title_id"] = test_id
                raw = json.dumps(metadata).encode()
            if name.endswith("/param.sfo"):
                if scenario == "manifest_only":
                    continue
                if scenario != "conflict":
                    raw = raw.replace(original_id.encode(), test_id.encode())
            after.writestr(name, raw)


def verify(cli, source):
    before_hash = hashlib.sha256(source.read_bytes()).digest()
    initial = run(cli, "inspect", str(source))
    title = initial["title_id"]
    test_id = "PPSA99997" if title != "PPSA99997" else "PPSA99996"
    with tempfile.TemporaryDirectory() as folder:
        directory = Path(folder)
        for scenario in ("both", "manifest_only", "sfo_only", "conflict"):
            fixture = directory / f"{scenario}.zip"
            alternate(source, fixture, title, test_id, scenario)
            if scenario == "conflict":
                run(cli, "inspect", str(fixture), should_pass=False)
                continue
            report = run(cli, "inspect", str(fixture))
            slot = report["slots"][0]
            fields = slot["sections"]["weapons"]["fields"]
            ammo = next(f for f in fields if f["key"].startswith("ammo-") and f["kind"] == "number")
            amount = int(ammo["value"]) + (1 if int(ammo["value"]) < ammo["max"] else -1)
            plan = directory / "request.json"
            plan.write_text(json.dumps([dict(scope=slot["id"], category="weapons", key=ammo["key"], value=str(amount))]))
            edited = directory / f"edited-{scenario}.zip"
            saved = run(cli, "apply", str(fixture), str(edited), str(plan))
            reopened = run(cli, "inspect", str(edited))
            assert saved["slots"] == reopened["slots"] and reopened["title_id"] == test_id
            with zipfile.ZipFile(fixture) as original, zipfile.ZipFile(edited) as copy:
                assert original.namelist() == copy.namelist()
                changed = [n for n in original.namelist() if original.read(n) != copy.read(n)]
                assert len(changed) == 1 and changed[0].endswith(("/SARC0000", "/memory.dat"))
    assert hashlib.sha256(source.read_bytes()).digest() == before_hash
    print(f"{title} passed alternate-ID, single metadata source, conflict and edited-copy checks")


if __name__ == "__main__":
    if len(sys.argv) < 3:
        raise SystemExit(__doc__)
    for filename in sys.argv[2:]:
        verify(Path(sys.argv[1]).resolve(), Path(filename))

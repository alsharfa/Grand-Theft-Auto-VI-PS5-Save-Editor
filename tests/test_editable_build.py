"""Exercise a modified interface resource without writing into the source tree."""
from base64 import b64decode
from pathlib import Path
import re
import shutil
import sys
from tempfile import TemporaryDirectory
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
import build


class SourceBuildTests(unittest.TestCase):
    def test_html_edit_is_present_in_rebuilt_engine(self):
        source = ROOT / "ui"
        with TemporaryDirectory() as tmp:
            custom = Path(tmp) / "custom-ui"
            shutil.copytree(source, custom)
            page = custom / "index.html"
            before = page.read_bytes()
            marker = b"<title>"
            self.assertEqual(before.count(marker), 1)
            expected = before.replace(marker, marker + b"Custom ")
            page.write_bytes(expected)
            bundled = build.source_assets(custom)
            self.assertIn(b"<title>Custom ", bundled["index.html"])
            logo = re.search(rb'<img class="mark" src="data:image/png;base64,([^"]+)"', bundled["index.html"])
            self.assertIsNotNone(logo)
            self.assertEqual(b64decode(logo[1], validate=True), (custom / "art/gta-vi-logo.png").read_bytes())
            for script in build.BUNDLED_SCRIPTS:
                self.assertNotIn(f'src="{script}"'.encode(), bundled["index.html"])
                self.assertIn((custom / script).read_bytes(), bundled["app.js"])
            engine = build.build_engine(build.vendor_files()[build.ENGINE], custom)
            _, offset, size = build.resources(engine)["index.html"]
            self.assertEqual(build.dec(engine[offset:offset + size]), bundled["index.html"])
            self.assertNotEqual(build.digest(engine), build.ENGINE_SHA256)
            self.assertEqual((source / "index.html").read_bytes(), before)

    def test_session_placeholders_survive_encoding(self):
        raw = (ROOT / "ui" / "close-guard.js").read_bytes()
        compressed = build.compress_asset("close-guard.js", raw)
        self.assertEqual(build.dec(compressed), raw)
        self.assertIn(build.ADDRESS, compressed)
        self.assertIn(build.TOKEN, compressed)


if __name__ == "__main__":
    unittest.main()

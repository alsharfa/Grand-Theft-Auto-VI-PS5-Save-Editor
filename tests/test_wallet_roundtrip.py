"""Exercise the production UI, HTTP transport and Go writer on a generated save."""

import argparse
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from threading import Thread
import time

from playwright.sync_api import expect, sync_playwright


ROOT = Path(__file__).resolve().parents[1]


class QuietAssets(SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


def wait_ready(process, marker):
    deadline = time.monotonic() + 30
    while not marker.exists():
        if process.poll() is not None:
            raise RuntimeError("Fixture server exited before startup")
        if time.monotonic() > deadline:
            raise TimeoutError("Fixture server did not start")
        time.sleep(0.03)
    return json.loads(marker.read_text(encoding="utf-8"))


def run(go, chromium):
    with tempfile.TemporaryDirectory(prefix="wallet-browser-") as folder:
        temp = Path(folder)
        module = temp / "desktop"
        shutil.copytree(ROOT / "desktop", module)
        shutil.copyfile(ROOT / "tests/browser_fixture_test.go", module / "browser_fixture_test.go")
        binary = temp / ("fixture.exe" if os.name == "nt" else "fixture")
        subprocess.run([go, "test", "-c", "-o", str(binary), "."], cwd=module, check=True)
        assets = ThreadingHTTPServer(("127.0.0.1", 0), partial(QuietAssets, directory=ROOT / "ui"))
        Thread(target=assets.serve_forever, daemon=True).start()
        try:
            origin = f"http://127.0.0.1:{assets.server_port}"
            env = dict(os.environ, WALLET_BROWSER_FIXTURE=str(temp), WALLET_BROWSER_ORIGIN=origin)
            with subprocess.Popen([str(binary), "-test.run=^TestBrowserWalletBridge$"], cwd=module, env=env) as fixture:
                try:
                    settings = wait_ready(fixture, temp / "ready.json")
                    with sync_playwright() as p, p.chromium.launch(executable_path=chromium) as browser:
                        page = browser.new_page()
                        errors, requests = [], []
                        page.on("pageerror", lambda error: errors.append(str(error)))

                        def track(response):
                            if response.url == settings[0] + "/editor" and response.request.method == "POST":
                                requests.append((response.request.post_data_json["op"], response.status))

                        page.on("response", track)
                        # The Windows launcher supplies these two settings at startup.
                        page.route(origin + "/close-guard.js", lambda route: route.fulfill(
                            content_type="text/javascript",
                            body="globalThis.__gtaOneSettings=" + json.dumps(settings) + ";",
                        ))
                        page.goto(origin + "/index.html")
                        page.locator("#single-launch-characters").click()
                        page.locator("#single-open").click()
                        expect(page.locator("#single-file")).to_have_text("SARC0000")
                        page.locator("#single-group").select_option("Money")
                        rows = page.locator("#single-rows")
                        rows.get_by_role("button", name="Lucia · Pocket cash · 146").click()
                        page.locator("#single-edit-value").fill("212")
                        page.get_by_role("button", name="Queue value").click()
                        page.locator("#single-review-button").click()
                        expect(page.locator("#single-review-rows tr")).to_have_count(1)
                        expect(page.locator("#single-review-rows")).to_contain_text("146 → 212")
                        page.locator("#single-save").click()
                        expect(page.locator("#single-characters [data-status]")).to_contain_text("Verified and opened")
                        expect(rows.get_by_role("button", name="Lucia · Pocket cash · 212")).to_be_visible()
                        expect(rows.get_by_role("button", name="Jason · Pocket cash · 9,999")).to_be_visible()
                        assert requests == [("open", 200), ("preview", 200), ("save", 200)], requests
                        assert not errors, errors
                    (temp / "check-export").touch()
                    if fixture.wait(timeout=15) != 0:
                        raise RuntimeError("Go could not independently verify the wallet export")
                finally:
                    if fixture.poll() is None:
                        fixture.terminate()
        finally:
            assets.shutdown()
            assets.server_close()
    print("PASS: Chromium opened a synthetic save, edited Lucia’s wallet, reviewed it and "
          "exported through the Go bridge. Reopened balances and the original file were verified.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--go", default="go", help="Go executable on PATH or an absolute path")
    parser.add_argument("--chromium", help="Path to Chromium. Defaults to Playwright’s installed browser.")
    opts = parser.parse_args()
    run(opts.go, opts.chromium)

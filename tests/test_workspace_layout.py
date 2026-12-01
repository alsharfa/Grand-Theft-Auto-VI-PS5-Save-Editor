"""Exercise the desktop workspace at narrow and short window sizes in Chromium."""

import argparse
import http.server
import threading
from functools import partial

from test_character_window import MOCK, Quiet, UI


SCENARIOS = """
(async () => {
    const el = id => document.getElementById(id);
    const click = id => el(id).click();
    function check(condition, message) { if (!condition) throw Error(message); }
    const tick = () => new Promise(resolve => setTimeout(resolve, 30));
    const bounds = node => node.getBoundingClientRect();
    const visible = node => Boolean(node.getClientRects().length);
    function insideScreen(node) {
        const rect = bounds(node);
        return rect.width > 0 && rect.left >= -1 && rect.right <= innerWidth + 1 &&
            rect.top >= -1 && rect.bottom <= innerHeight + 1;
    }
    function press(key, ctrlKey=false) {
        document.activeElement.dispatchEvent(new KeyboardEvent("keydown", {key, ctrlKey, bubbles:true, cancelable:true}));
    }
    function showMenu(id) {
        const trigger = el(id).querySelector("summary");
        trigger.focus();
        trigger.click();
        check(el(id).open, "Could not open " + id);
        return trigger;
    }
    function navFor(page) {
        return visible(el("tabs")) ? el("tabs").querySelector('[data-page="'+page+'"]') : el("section-switch");
    }
    const invoke = window.__TAURI__.core.invoke;
    window.__TAURI__.core.invoke = async (...args) => {
        const file = await invoke(...args);
        if (args[0] === "open_save") file.report.slots[0].sections.cars.fields.push({
            key:"record-6882fa73", label:"Enduro", value:"Recorded", kind:"info", detail:"Saved body"
        });
        return file;
    };
    click("start"); await tick();
    check(!el("workspace").hidden, "Opening a story reaches the workspace");
    check(document.activeElement === navFor("bank"), "Opening a save focuses the visible section navigation");
    const file = showMenu("open-actions");
    check(insideScreen(el("slot-zip")), "Export files is reachable in File");
    press("Escape"); check(!el("open-actions").open && document.activeElement === file, "File Escape returns focus");
    const ref = showMenu("reference-menu");
    check(insideScreen(el("catalog-open")) && insideScreen(el("trophies-open")), "Reference actions fit the viewport");
    click("trophies-open"); await tick();
    check(el("trophy-dialog").open && !el("reference-menu").open, "Trophy tracker opens from Reference");
    click("trophy-done");
    await tick();
    check(document.activeElement === ref, "Closing the tracker returns focus to Reference (focused " + (document.activeElement.id || document.activeElement.tagName) + ")");
    const cars = el("tabs").querySelector('[data-page="cars"]');
    if (visible(cars)) { cars.focus(); cars.click(); }
    else {
        el("section-switch").value = "cars";
        el("section-switch").dispatchEvent(new Event("change"));
    }
    check(el("field-section-name").textContent === "Vehicles" && el("stored-vehicles").open, "Saved vehicles available on entry");
    const row = el("stored-vehicle-list").querySelector("[data-vehicle-search]");
    const name = bounds(row.children[0]), replace = bounds(row.children[2]), remove = bounds(row.children[3]);
    check(name.right <= replace.left + 1 && replace.right <= remove.left + 1, "Car and its actions stay in reading order");
    const bodyOnly = row.parentNode.querySelector('[data-vehicle-search*="saved body only"]');
    const bodyName = bounds(bodyOnly.children[0]), bodyState = bounds(bodyOnly.children[1]);
    check(bodyOnly.children.length === 2 && bodyName.width > 0 && bodyState.width > 0 &&
        Math.abs(bodyName.left - name.left) < 2, "Body-only records keep a left-aligned name and visible state");
    press("f", true); check(document.activeElement === el("garage-query"), "Find targets the open garage");
    const panel = document.querySelector("#workspace>.panel");
    panel.scrollTop = panel.scrollHeight;
    check(insideScreen(el("export")), "Saving stays reachable while scrolling Vehicles");
    check(document.documentElement.scrollWidth <= innerWidth + 1, "No horizontal document overflow");
    check(document.documentElement.scrollHeight <= innerHeight + 1, "Workspace scroll stays in the edit panel");
    if (visible(cars)) {
        const last = el("tabs").lastElementChild;
        cars.focus(); press("End");
        check(document.activeElement === last && bounds(last).left < bounds(el("tabs")).right,
            "The last section stays in the visible navigation column");
    }
    showMenu("open-actions"); click("workspace-home"); await tick();
    check(!el("welcome").hidden && document.activeElement === el("resume-workspace"), "Home focuses Resume editing");
    click("resume-workspace"); await tick();
    check(document.activeElement === navFor(el("section-switch").value), "Resume returns to active section navigation");
    return {width:innerWidth, height:innerHeight, panelHeight:Math.round(bounds(panel).height)};
})()
"""


def run(chromium):
    from playwright.sync_api import sync_playwright

    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), partial(Quiet, directory=UI)) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            with sync_playwright() as runner:
                browser = runner.chromium.launch(executable_path=chromium)
                try:
                    for width, height in [(320, 568), (390, 640), (768, 500), (1060, 640)]:
                        page = browser.new_page(viewport={"width": width, "height": height})
                        try:
                            page.add_init_script(MOCK)
                            page.goto(f"http://127.0.0.1:{server.server_port}")
                            print(page.evaluate(SCENARIOS))
                        finally:
                            page.close()
                finally:
                    browser.close()
        finally:
            server.shutdown()
            thread.join()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chromium", help="Path to the Chromium executable")
    run(parser.parse_args().chromium)

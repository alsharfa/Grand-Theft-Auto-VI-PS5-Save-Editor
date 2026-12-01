"""Exercise Saved vehicles row actions in a real DOM with controlled native dialogs.

Run with python tests/test_vehicle_actions.py [--chromium PATH] after installing
Python Playwright and its Chromium browser as described in tests/README.md.
"""
import argparse
import http.server
import threading
from functools import partial
from pathlib import Path

UI = Path(__file__).resolve().parents[1] / "ui"

SCENARIOS = """
(async () => {
    const byId = id => document.getElementById(id);
    const check = (condition, description) => { if (!condition) throw Error(description); };
    const tick = () => new Promise(resolve => setTimeout(resolve, 25));
    const change = (control, value) => {
        control.value = value;
        control.dispatchEvent(new Event("change", {bubbles: true}));
    };
    const fingerprint = "f".repeat(64);
    const source = "model-00675ed7", incoming = "model-cb84df29";
    function slot(id, linkKey) {
        const fields = [
            {key:source, label:"Chimera", value:"outside", detail:"Registered outside", kind:"info"},
            {key:linkKey, label:"Replace Chimera", value:source, detail:"Replace this registration", kind:"choice",
             options:[{value:source, label:"Chimera"}, {value:incoming, label:"Ganado"}]},
            {key:"record-6882fa73", label:"Enduro", value:"Recorded", detail:"Saved body.", kind:"info"},
            {key:"model-2bd3b846", label:"Unlinked car", value:"Unlinked inventory row", detail:"Unlinked.", kind:"info"},
        ];
        if (id === "manual") fields.push({...fields[1], key:"replace-ccdd0055"});
        return {id, can_export_slot:true, bank:10, inventories:[], sections:{cars:{fields}}};
    }
    const file = {name:"Two slots.zip", report:{
        fingerprint, zipped:true, changed:[], slots:[slot("manual","replace-ccdd0044"),slot("autosave","replace-56789abc")]
    }};
    const exports = [], removals = [];
    window.__TAURI__ = {core:{invoke:async (command, args) => {
        if (command === "open_save") return file;
        if (command === "export_save") {exports.push(args); return null;}
        throw Error("Unexpected operation " + command);
    }}};
    const checks = [];
    window.VehicleFiles = {sourceFor:()=>null, open:async(f,id,ctx)=>{
        check(ctx.fingerprint===fingerprint,"checks verify the original fingerprint");
        if(f.name!=="Two slots.zip") throw Error("This file differs from the open save.");
        checks.push(id); return {story:new Uint8Array([id==="manual"?1:2]),name:f.name,pack:async b=>b};
    }};
    window.VehicleRemoval = {inspect:b=>b[0]===1 ? [
        {link:"ccdd0044",model:"00675ed7",canRemove:false,reason:"This vehicle has an attachment or cargo registration."},
        {link:"ccdd0055",model:"00675ed7",canRemove:true,reason:""}
    ]:[{link:"56789abc",model:"00675ed7",canRemove:true,reason:""},
        {link:"deadf00d",model:"f1e2d3c4",canRemove:false,reason:"Another saved record refers to this vehicle."}],remove:(b,link)=>{removals.push(link);return b;}};
    function pick(name) {
        const input=byId("vehicle-check-file"), selection=new DataTransfer();
        selection.items.add(new File(["test"],name));input.files=selection.files;
        input.dispatchEvent(new Event("change"));
    }
    let readyToNavigate = false;
    document.addEventListener("editor-save-opened", () => {
        readyToNavigate = !byId("tabs").querySelector("[data-page=cars]").disabled;
    }, {once:true});
    byId("single-launch-vehicle").click(); byId("single-vehicle-open").click();
    await tick();
    check(readyToNavigate && !byId("single-vehicle").open && byId("stored-vehicles").open,
        "Vehicle presets opens the garage after the native operation enables navigation");
    const visibleNavigation = byId("tabs").getClientRects().length ? byId("tabs").querySelector('[data-page=cars]') : byId("section-switch");
    check(document.activeElement === visibleNavigation, "Keyboard focus on visible section navigation");
    change(byId("scope"), "both");
    function sections() { return [...byId("stored-vehicle-list").querySelectorAll("section")]; }
    check(sections().length === 2, "Separate slot vehicle lists");
    check(sections()[0].querySelectorAll("[data-remove-vehicle]").length===2, "Duplicate model shows distinct registrations");
    check(sections().every(section=>[...section.querySelectorAll("[data-remove-vehicle]")].every(b=>b.disabled)),
        "Removal stays unavailable before verification");
    byId("vehicle-check-file").click=()=>{};byId("vehicle-check").click();
    pick("Wrong.zip");await tick();
    check(byId("vehicle-check-status").textContent.includes("differs") &&
        sections()[1].querySelector("[data-remove-vehicle]").disabled,"wrong source rejected");
    pick("Two slots.zip");await tick();
    const [manual, auto] = sections();
    const buttons = manual.querySelectorAll("[data-remove-vehicle]");
    check(auto.textContent.includes("F1E2D3C4") && auto.querySelectorAll("[data-remove-vehicle]").length===2,
        "A registered model omitted from the native catalogue still appears after checking");
    check(checks.join(",")==="manual,autosave" && byId("vehicle-check-controls").hidden, "One selection checks both slots");
    check(buttons[0].disabled && !buttons[1].disabled && manual.textContent.includes("cargo registration") &&
        manual.textContent.includes("CCDD0044") && manual.textContent.includes("CCDD0055"),"Duplicate links and per-car reasons");
    const find = value => {
        byId("garage-query").value = value;
        byId("garage-query").dispatchEvent(new Event("input"));
        return sections().filter(s=>!s.hidden).flatMap(s=>[...s.querySelectorAll("[data-vehicle-search]")].filter(r=>!r.hidden));
    };
    check(find("CHIMERA").length === 3, "Finds both Manual registrations and the Autosave registration");
    const matching = find("0xccdd0055 Chimera");
    check(matching.length === 1 && matching[0].contains(buttons[1]) && auto.hidden,
        "Search by name and exact registration keeps the matching action");
    check(byId("garage-count").textContent.includes("1 eligible for removal"), "Eligibility count follows the filtered registration");
    check(find("unknown vehicle").length === 0 && byId("garage-count").textContent.includes("No matching"),
        "Empty search result is explained");
    byId("garage-clear").click();
    check(!auto.hidden && !manual.hidden && document.activeElement===byId("garage-query"),
        "Clearing the search restores both slots and keyboard focus");
    const waitDialog=async slotSection=>{
        slotSection.click();await tick();
        const dialog=byId("vehicle-remove-dialog");
        check(dialog?.open && !dialog.querySelector("button.primary").disabled,
            "Verified confirmation for " + slotSection.getAttribute("aria-label") + ": " + (dialog?.textContent || "no dialog"));
        window.VehicleFiles.save=async()=>{
            let blocked=false;window.closeRequest({preventDefault:()=>{blocked=true;}});
            check(blocked && byId("close-guard-discard").hidden,"window close allowed while saving garage copy");
            byId("close-guard-keep").click();
            return {mode:"cancelled"};
        };
        dialog.querySelector("button.primary").click();await tick();
        check(dialog.textContent.includes("Save canceled"),"cancelled removal export could not be retried");
        let blocked=false;window.closeRequest({preventDefault:()=>{blocked=true;}});
        check(!blocked,"cancelled garage save kept close blocked");
        dialog.querySelector("button").click();await tick();
    };
    await waitDialog(buttons[1]);
    await waitDialog(auto.querySelector("[data-remove-vehicle]"));
    check(removals.join(",")==="ccdd0055,56789abc","Both confirmations prepare the individually targeted registrations");
    auto.querySelector('[aria-label^="Replace "]').click();
    check(byId("scope").value === "autosave" && byId("entry").value === "replace-56789abc", "Replace targets selected slot and link");
    check(document.activeElement === byId("amount") && byId("amount").options.length === 2, "Focus and compatible models");
    change(byId("amount"), incoming);
    check(window.hasPendingVehicleExportConflict(), "Replacement uses pending-edit guard");
    byId("stored-vehicles").open = true;
    await tick();
    const remove = sections()[0].querySelector("[data-remove-vehicle]");
    check(remove.disabled && !byId("vehicle-removal-pending").hidden, "Pending edits block removal");
    remove.click();
    check(removals.length === 2, "Pending replacement prevents a separate removal");
    byId("pending").click(); byId("review-save").click();
    await tick();
    check(exports.length === 1 && exports[0].fingerprint === fingerprint, "Export uses open document");
    const edits = exports[0].changes;
    check(edits.length === 1 && edits[0].scope === "autosave" && edits[0].category === "cars" &&
          edits[0].key === "replace-56789abc" && edits[0].value === incoming, "Native export receives one exact replacement");
    byId("close-review").click();
    byId("revert").click();
    check(!window.hasPendingVehicleExportConflict() && !remove.disabled, "Revert restores removal");
    window.singleEditorRequest = async request => {
        if (request.op !== "open") throw Error("Unexpected character operation " + request.op);
        return {document:"char-doc", name:"Characters.zip", slot:"Manual", slots:["Manual"], notes:[], fields:[
            {id:"wallet", group:"Money", name:"Pocket cash", jason:10, lucia:10, min:0, max:100, writable:true}
        ]};
    };
    byId("single-launch-characters").click();
    byId("single-open").click();
    await tick();
    byId("single-rows").querySelector('[aria-label^="Lucia"]').click();
    byId("single-edit-value").value = "11";
    byId("single-edit-form").querySelector('[type="submit"]').click();
    byId("single-characters").querySelector("[data-close]").click();
    check(window.hasPendingVehicleExportConflict() && remove.disabled, "Unexported character edit blocks removal");
    // Some native reports omit every vehicle field; the original story still has registrations.
    file.report.slots[0].sections.cars.fields = [];
    window.__TAURI__.core.invoke = async () => ({...file});
    byId("open").click();
    await tick();
    byId("tabs").querySelector("[data-page=cars]").click();
    change(byId("scope"), "manual");
    byId("stored-vehicles").open = true;
    await tick();
    check(!byId("vehicle-check-controls").hidden, "Original-file check remains available for an empty vehicle report");
    byId("vehicle-check").click();
    pick("Two slots.zip");
    await tick();
    check(sections()[0].querySelectorAll("[data-remove-vehicle]").length===2,
        "Checking an empty report recovers the two registrations actually present");
    return "PASS: registered actions, garage search, empty native report, two slots, replacement export, pending queues, keyboard focus";
})()
"""


def run(browser_path):
    from playwright.sync_api import sync_playwright
    from test_character_window import MOCK

    handler = partial(http.server.SimpleHTTPRequestHandler, directory=str(UI))
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            with sync_playwright() as runner:
                browser = runner.chromium.launch(executable_path=browser_path)
                try:
                    for width in (390, 1060):
                        page = browser.new_page(viewport={"width": width, "height": 780})
                        try:
                            page.add_init_script("(function(){"+MOCK+"})();")
                            page.goto(f"http://127.0.0.1:{server.server_port}")
                            print(f"{width}px — {page.evaluate(SCENARIOS)}")
                        finally:
                            page.close()
                finally:
                    browser.close()
        finally:
            server.shutdown()
            thread.join()


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("--chromium")
    run(args.parse_args().chromium)

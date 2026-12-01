"""Browser interaction checks against the full editor DOM with controlled file-dialog outcomes."""

import argparse
import http.server
import threading
from functools import partial
from pathlib import Path

from playwright.sync_api import expect, sync_playwright


UI = Path(__file__).resolve().parents[1] / "ui"
MOCK = """
    window.savePicks = [];
    window.__TAURI__ = {
      core: {invoke: async (command, options) => {
        if(command !== 'open_save') throw new Error('Unexpected full editor operation');
        window.savePicks.push(options.folder);
        if(window.pickResult === 'cancel') return null;
        if(window.pickResult === 'error') throw new Error('Test picker failed');
        return {name:options.folder?'My decoded folder':'Synthetic.zip',report:{fingerprint:'a'.repeat(64),changed:[],zipped:true,
          slots:[{id:'manual',bank:10,can_export_slot:true,inventories:[],sections:{
            bank:{fields:[{key:'checking',label:'Checking balance',kind:'number',value:'10',min:0,max:100,detail:'Checking balance'}]},
            cars:{fields:[{key:'model-00675ed7',label:'Chimera',kind:'info',value:'outside',detail:'Registered outside'}]}
          }}]}};
      }},
      window: {getCurrentWindow:()=>({onCloseRequested: async cb=>{window.closeRequest=cb;}, destroy:async()=>{}})}
    };
    const sample = (id,group,name,jason,lucia,max=999)=>{
      return {id,group,name,jason,lucia,min:0,max,writable:true,
        limits:{Jason:{min:0,max},Lucia:{min:0,max}}};
    };
    const slots = ['Manual','Auto'];
    let opened = 0;
    function state(slot='Manual'){
      const fields=[{...sample('wallet','Money','Pocket cash',352,146),limits:{Jason:{min:0,max:999},Lucia:{min:0,max:350}}},
          {...sample('level','Skills','Strength',4,4,5),repairOwners:['Lucia']},
          {...sample('hat','Worn clothes','Headwear',1,1,1),wornName:{Lucia:'Red cap',Jason:'Grey hat'}},
          {...sample('shirt','Worn clothes','Top',1,1,1),wornName:{Lucia:'Green tee',Jason:'Blue tee'}},
          sample('unknown','Debug','Read-only',null,999)];
      fields[4].writable=false;
      return {document:'doc-'+opened,slot,slots,name:opened>1?'Edited.zip':'Original.zip',fields,notes:['Example note']};
    }
    window.calls=[];
    window.mockEditorRequest=async (q)=>{
      window.calls.push(q);
      if(q.op==='open')return (!opened++ || !window.cancelOpen)? state():null;
      if(q.op==='fields')return state(q.slot);
      if(q.op==='upgrades')return [];
      if(q.op==='cargo'){
        if(q.document!=='a'.repeat(64))throw new Error('Wrong save fingerprint');
        return {name:'Synthetic.zip',slots:[
          {name:'Manual',fields:[{name:'Test car · bag',note:'Trunk storage',jason:null,lucia:2}],notes:[]},
          {name:'Autosave',fields:[],notes:[]}
        ]};
      }
      if(q.op==='preview'){
        if(window.badPreview){window.badPreview=false;throw new Error('Invalid combination');}
        return {changes:q.changes.map(c=>{
           const f=state(c.slot).fields.find(f=>f.id===c.id);
           return {...c,name:f.name,group:f.group,before:f[c.who.toLowerCase()]};
        })};
      }
      if(q.op==='save'){ if(!window.allowSave)return null; opened++;return state(q.slot); }
      if(q.op==='vehicle'){
        if(window.cancelDonor)return null;
        const source={source:'Donor.zip',readableSlots:2};
        return window.emptyVehicle?
          {...source,name:'',added:null,duplicates:2,skipped:1,unavailable:null}:
          {...source,name:window.cancelEdition?'':'Custom.exe',added:['Example car'],duplicates:1,skipped:0,unavailable:['backup']};
      }
      throw new Error('Unexpected request');
    };
"""


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


def check_vehicle_workspace(page, origin):
    """Check target and donor picker routing independently of native dialogs."""
    page.set_viewport_size({"width": 1060, "height": 780})
    target = page.locator("#single-vehicle-open")
    vehicle = page.locator("#single-vehicle")
    launch = page.locator("#single-launch-vehicle")
    for folder, name in [(False, "Synthetic.zip"), (True, "My decoded folder")]:
        page.goto(origin)
        page.evaluate("() => { window.singleEditorRequest = window.mockEditorRequest; }")
        launch.click()
        expect(target).to_be_visible()
        if not folder:
            page.evaluate("window.pickResult = 'cancel'")
            target.click()
            expect(vehicle).to_be_visible()
            expect(page.locator("#workspace")).to_be_hidden()
            page.evaluate("window.pickResult = 'error'")
            target.click()
            expect(vehicle).to_contain_text("Test picker failed")
            expect(page.locator("#workspace")).to_be_hidden()
            page.evaluate("window.pickResult = ''")
        picker = page.locator("#single-vehicle-folder") if folder else target
        picker.click()
        expect(vehicle).to_be_hidden()
        expect(page.locator("#source-name")).to_have_text(name)
        expect(page.locator("#section-switch")).to_have_value("cars")
        saved = page.locator("#stored-vehicles")
        expect(saved).to_have_attribute("open", "")
        expect(saved).to_contain_text("Chimera")
        expect(saved).to_contain_text("Registered")
        assert page.evaluate("window.savePicks") == ([True] if folder else [False] * 3)
        assert page.evaluate("window.calls") == []

        # Reopening Vehicles on the current target must not choose another
        # file or clear a pending change in a different editor section.
        page.locator("#tabs [data-page=bank]").click()
        page.locator("#amount").fill("11")
        expect(page.locator("#pending")).to_have_text("1 pending change")
        launch.click()
        expect(page.locator("#single-vehicle-file")).to_contain_text(name)
        target.click()
        expect(page.locator("#section-switch")).to_have_value("cars")
        expect(page.locator("#pending")).to_have_text("1 pending change")
        assert page.evaluate("window.savePicks") == ([True] if folder else [False] * 3)
        assert page.evaluate("window.calls") == []

        launch.click()
        page.locator("#single-vehicle-another").click()
        expect(page.locator("#review")).to_be_visible()
        page.locator("#close-review").click()
        expect(vehicle).to_be_visible()
        expect(page.locator("#pending")).to_have_text("1 pending change")
        page.locator("#single-vehicle-folder").click()
        page.evaluate("window.pickResult = 'cancel'")
        page.locator("#discard").click()
        expect(vehicle).to_be_visible()
        expect(page.locator("#single-vehicle-file")).to_contain_text(name)
        expect(page.locator("#pending")).to_have_text("1 pending change")


def run(executable):
    with sync_playwright() as p:
        srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), partial(Quiet, directory=UI))
        thread = threading.Thread(target=srv.serve_forever, daemon=True)
        thread.start()
        try:
            browser = p.chromium.launch(executable_path=executable, args=["--no-sandbox"])
            page = browser.new_page(viewport={"width":390, "height":720})
            page.set_default_timeout(3000)
            errors = []
            page.on("pageerror", lambda exc: errors.append(str(exc)))
            page.add_init_script(MOCK)
            page.goto(f"http://127.0.0.1:{srv.server_port}")
            page.evaluate("() => { window.singleEditorRequest = window.mockEditorRequest; }")
            get = lambda name: page.locator("#single-"+name)
            get("launch-characters").focus()
            page.keyboard.press("Enter")
            expect(get("open")).to_be_focused()
            page.keyboard.press("Enter")
            expect(get("file")).to_have_text("Original.zip")
            expect(get("rows").locator("tr")).to_have_count(5)
            get("group").select_option("Money")
            expect(get("rows").locator("tr")).to_have_count(1)
            get("rows").get_by_role("button",name="Lucia · Pocket cash · 146").click()
            expect(get("edit-value")).to_be_focused()
            get("edit-value").fill("351")
            page.keyboard.press("Enter")
            expect(get("edit").get_by_role("status")).to_contain_text("0 to 350")
            get("edit-value").fill("$ 200")
            page.keyboard.press("Enter")
            expect(get("counter")).to_contain_text("1 pending")
            get("group").select_option("Skills")
            get("rows").get_by_role("button",name="Lucia · Strength · 4").click()
            get("repair").check()
            get("edit-form").get_by_role("button",name="Queue value").click()
            expect(get("counter")).to_contain_text("2 pending")
            get("clothes-button").click()
            layer = get("clothes-list").get_by_role("checkbox",name="Green tee")
            layer.uncheck()
            get("person").select_option("Jason")
            expect(get("clothes-list").get_by_role("checkbox",name="Blue tee")).to_be_checked()
            get("person").select_option("Lucia")
            expect(layer).not_to_be_checked()
            get("clear").click()
            expect(get("counter")).to_contain_text("3 pending")
            page.keyboard.press("Escape")
            expect(get("characters")).not_to_be_visible()
            page.evaluate("window.closeRequest({preventDefault(){}})")
            expect(page.locator("#close-guard-text")).to_contain_text("3 pending")
            page.locator("#close-guard-keep").click()
            get("launch-characters").click()
            get("slot").select_option("Auto")
            expect(get("counter")).to_contain_text("Auto · 3 pending")
            get("group").select_option("")
            get("filter").fill("red cap")
            expect(get("rows").locator("tr")).to_have_count(1)
            get("rows").get_by_role("button",name="Lucia · Headwear").click()
            expect(get("person")).to_be_disabled()
            get("clear").click()
            get("open").click()
            expect(get("replace-keep")).to_be_focused()
            page.evaluate("window.cancelOpen=true")
            get("replace-open").click()
            expect(get("file")).to_have_text("Original.zip")
            get("copy-button").click()
            expect(get("copy-context")).to_contain_text("already has")
            expect(get("copy-apply")).to_be_disabled()
            page.keyboard.press("Escape")
            expect(get("characters")).to_be_visible()
            page.evaluate("window.badPreview=true")
            get("review-button").click()
            expect(get("review").get_by_role("status")).to_have_text("Invalid combination")
            expect(get("review-rows").locator("tr")).to_have_count(4)
            expect(get("save")).to_be_disabled()
            get("review-rows").get_by_role("button",name="Remove Lucia’s Headwear in Auto").click()
            get("check").click()
            expect(get("save")).to_be_enabled()
            for name in ("review","review-rows","save"):
                box = get(name).bounding_box()
                assert box["width"] <= 390 and box["x"] >= -1 and box["x"]+box["width"]<=391,(name,box)
            get("save").click()
            expect(get("review")).to_be_visible()
            expect(get("review-rows").locator("tr")).to_have_count(3)
            page.evaluate("window.allowSave=true")
            get("save").click()
            expect(get("file")).to_have_text("Edited.zip")
            expect(get("review-button")).to_be_disabled()
            page.keyboard.press("Escape")
            get("launch-vehicle").click()
            get("vehicle-import").click()
            expect(get("vehicle-result")).to_contain_text("Custom.exe")
            expect(get("vehicle-result")).to_contain_text("Example car")
            expect(get("vehicle-result")).to_contain_text("Read Donor.zip · 2 story slots")
            page.evaluate("window.cancelEdition=true")
            get("vehicle-import").click()
            expect(get("vehicle-result")).to_contain_text("Custom editor not saved")
            page.evaluate("window.emptyVehicle=true")
            get("vehicle-import").click()
            expect(get("vehicle-result")).to_contain_text("No new vehicle placements")
            page.evaluate("window.cancelDonor=true")
            get("vehicle-import").click()
            expect(get("vehicle-result")).to_be_hidden()
            page.keyboard.press("Escape")
            page.set_viewport_size({"width":1060, "height":780})
            page.locator("#start").click()
            page.locator("#tabs [data-page=cars]").click()
            page.locator("#inspect-cargo").click()
            expect(get("cargo-file")).to_have_text("Synthetic.zip")
            get("cargo-slot").select_option("Manual")
            expect(get("cargo-results").get_by_role("cell")).to_have_text(["Lucia","2"])
            get("cargo-slot").select_option("Autosave")
            expect(get("cargo-results")).to_contain_text("No supported trunk records")
            page.keyboard.press("Escape")
            assert page.evaluate("window.calls.every(c=>!('path' in c))")
            check_vehicle_workspace(page, f"http://127.0.0.1:{srv.server_port}")
            assert not errors,errors
            browser.close()
            print("PASS: character and vehicle windows, per-player bounds, keyboard, "
                  "clothing, slots, cancellations, preview recovery, cargo inspection, vehicle "
                  "target file and folder opening, active-save reuse, and 390px layout.")
        finally:
            srv.shutdown()
            srv.server_close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--chromium", help="Path to Chromium. Defaults to Playwright’s installed browser.")
    run(parser.parse_args().chromium)

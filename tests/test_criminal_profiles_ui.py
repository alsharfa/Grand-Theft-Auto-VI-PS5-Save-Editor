"""Run the integrated profile UI against a decoded JSAV with a simulated Windows picker.

Usage: python tests/test_criminal_profiles_ui.py PATH_TO_STORY [--chromium PATH].
Only the fixture supplied on the command line is available to the local test server.
"""
import argparse
import http.server
import io
import zipfile
from functools import partial
from pathlib import Path
from threading import Thread

UI = Path(__file__).resolve().parents[1] / "ui"
SCENARIOS = r"""(async () => {
    const $ = id => document.getElementById(id);
    const check = (v,s) => {if (!v) throw Error(s);};
    async function wait(test) {
        for (let i=0; i<200; i++) { if (test()) return; await new Promise(r=>setTimeout(r,10)); }
        throw Error("Timed out. " + $("cp-status").textContent);
    }
    const bytes = new Uint8Array(await (await fetch("/test-fixture")).arrayBuffer());
    // Exercise an untouched score that is not exactly representable as binary32.
    const original = CriminalProfile.inspect(bytes);
    check(Number.isFinite(original.Jason) && Number.isFinite(original.Lucia), "fixture needs both characters");
    const fixture = CriminalProfile.edit(bytes, {Lucia:-12.123457});
    const asFile = (raw) => new File([raw], "SARC0000");
    const sha = async raw=>Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256",raw)), n=>n.toString(16).padStart(2,"0")).join("");
    const fingerprint = await sha(fixture);
    const opts = {name:"SARC0000", report:{fingerprint, zipped:false, changed:[], slots:[
        {id:"manual",can_export_slot:true,inventories:[],sections:{}}]}};
    window.__TAURI__.core.invoke = async cmd => {check(cmd==="open_save","unexpected native operation"); return opts;};
    $("start").click(); await wait(()=>!$("workspace").hidden);
    $("criminal-profiles-open").click();
    const dialog=$("criminal-profiles-dialog");
    check(dialog.open && $("cp-slot").value==="manual" && $("cp-slot").disabled,"workspace slot");
    function select(raw) {
        const transfer=new DataTransfer();transfer.items.add(asFile(raw));
        $("cp-file").files=transfer.files;
        $("cp-file").dispatchEvent(new Event("change"));
    }
    select(new Uint8Array(120)); await wait(()=>dialog.getAttribute("aria-busy")==="false");
    check($("cp-prepare").disabled && $("cp-values").hidden,"wrong input");
    select(fixture); await wait(()=>!$("cp-values").hidden);
    check($("cp-jason").valueAsNumber===original.Jason && $("cp-lucia").valueAsNumber===-12.123457,"character values");
    const bounds = dialog.getBoundingClientRect();
    check(bounds.left >= 0 && bounds.right <= document.documentElement.clientWidth + 1, "dialog extends beyond viewport");
    check(dialog.scrollWidth <= dialog.clientWidth + 1, "criminal profiles has horizontal scrolling");
    check($("cp-prepare").disabled,"initial fractional score erroneously dirty");
    function enter(who,v){const n=$("cp-"+who);n.value=v;n.dispatchEvent(new Event("input"));}
    function requestClose() {
        let prevented = false;
        window.closeRequest({preventDefault:()=>{prevented=true;}});
        return prevented;
    }
    check(!requestClose(), "viewing saved scores marked the document dirty");
    enter("jason","-99.123456");
    check($("cp-jason").getAttribute("aria-invalid")==="true" && $("cp-prepare").disabled &&
        $("cp-status").textContent.includes("Try "), "precision error was deferred until review");
    enter("jason","2");check($("cp-prepare").disabled && $("cp-jason").getAttribute("aria-invalid")==="true","out of bounds");
    enter("jason","-2.5");
    check(requestClose() && $("close-guard").open && $("close-guard-text").textContent.includes("1 pending change"),
        "native window close ignored a profile draft");
    $("close-guard-keep").click();
    check(dialog.open && $("cp-jason").valueAsNumber===-2.5, "keep editing lost a profile draft");
    const previousGuard=window.hasPendingVehicleExportConflict;
    window.hasPendingVehicleExportConflict=()=>true;
    $("cp-prepare").click();check($("cp-save").hidden, "pending edits allowed export");
    window.hasPendingVehicleExportConflict=previousGuard;enter("jason","-2.5");
    $("cp-prepare").click();await wait(()=>!$("cp-save").hidden);
    check($("cp-review").textContent.includes("Jason") && !$("cp-review").textContent.includes("Lucia"),"wrong review owner");
    let writes=0, output=new Uint8Array(),cancel=true;
    window.showSaveFilePicker=async ({suggestedName})=>{
        check(requestClose() && $("close-guard-discard").hidden, "allowed native window close during profile save");
        $("close-guard-keep").click();
        if(cancel){cancel=false;throw new DOMException("Canceled","AbortError");}
        return {name:suggestedName,getFile:async()=>new File([output],suggestedName),
            createWritable:async()=>({write:async b=>{writes++;output=Uint8Array.from(b);},close:async()=>{}})};
    };
    $("cp-save").click();await wait(()=>$("cp-status").textContent.includes("canceled"));
    check(!writes && !$("cp-save").disabled,"cancel recovery");
    $("cp-save").click();await wait(()=>$("cp-close").textContent==="Close");
    const after=CriminalProfile.inspect(output);
    check(writes===1 && after.Jason===-2.5 && after.Lucia===-12.123457,"verified exported characters");
    check(!requestClose(), "saved profile left stale pending or busy state");
    check(await sha(fixture)===fingerprint,"input modified");
    $("cp-close").click();check(!dialog.open && document.activeElement===$("criminal-profiles-open"),"close focus");
    $("criminal-profiles-open").click();await wait(()=>!$("cp-values").hidden);
    check(dialog.open && $("cp-jason").valueAsNumber===original.Jason && $("cp-prepare").disabled,"stale reopened dialog");
    enter("jason","-3");$("cp-close").click();
    check(!requestClose(),"discarded profile left stale pending state");
    window.hasPendingVehicleExportConflict=()=>true;
    $("criminal-profiles-open").click();await wait(()=>!$("cp-values").hidden);
    check($("cp-jason").disabled && $("cp-professional").disabled && $("cp-status").textContent.includes("pending"),
        "pending edits in another tool allowed unexportable new profile drafts");
    window.hasPendingVehicleExportConflict=previousGuard;
    $("cp-close").click();
    return {original,edited:after,outputBytes:output.length};
})()"""

ZIP_SCENARIOS = r"""(async () => {
    const $ = id => document.getElementById(id);
    const check = (condition, message) => { if (!condition) throw Error(message); };
    const wait = async predicate => {
        for (let i=0; i<350; i++) { if (predicate()) return; await new Promise(resolve=>setTimeout(resolve,15)); }
        throw Error("Timed out. " + $("cp-status").textContent);
    };
    const bytes = new Uint8Array(await (await fetch("/test-zip")).arrayBuffer());
    const archive = GarageArchive.open(bytes,"example.zip");
    const auto = archive.slots.find(s=>s.slotId==="autosave");
    const distinct = CriminalProfile.edit(await GarageArchive.read(archive,auto), {Jason:-31, Lucia:-21});
    const manual = archive.slots.find(s=>s.slotId==="manual");
    const manualBefore = CriminalProfile.inspect(await GarageArchive.read(archive,manual));
    const input = GarageArchive.replace(archive, auto, distinct);
    const fingerprint = Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256",input)), n=>n.toString(16).padStart(2,"0")).join("");
    const slots = ["manual","autosave"].map(id=>({id,can_export_slot:true,inventories:[],sections:{}}));
    window.__TAURI__.core.invoke = async cmd => { check(cmd==="open_save","unexpected native call"); return {name:"example.zip",report:{fingerprint,zipped:true,changed:[],slots}}; };
    $("start").click(); await wait(()=>!$("workspace").hidden);
    $("criminal-profiles-open").click();
    const t = new DataTransfer(); t.items.add(new File([input],"example.zip"));
    $("cp-file").files=t.files; $("cp-file").dispatchEvent(new Event("change")); await wait(()=>!$("cp-values").hidden);
    const slot=$("cp-slot"), target=$("cp-target"), review=$("cp-prepare"), save=$("cp-save");
    const j=$("cp-jason"), l=$("cp-lucia");
    const set = (control,v) => {control.value=v; control.dispatchEvent(new Event("input"));};
    const switchSlot = async id => {slot.value=id;slot.dispatchEvent(new Event("change"));await wait(()=>!slot.disabled && !$("cp-values").hidden);};
    target.value="Jason";$("cp-professional").click();
    check(j.valueAsNumber===0 && l.valueAsNumber===manualBefore.Lucia,"Jason-only preset touched Lucia");
    await switchSlot("autosave");check(j.valueAsNumber===-31 && l.valueAsNumber===-21,"independent slot scores");
    target.value="both";$("cp-professional").click();
    check(j.valueAsNumber===0 && l.valueAsNumber===0,"both-character preset");
    set(j,"-31");set(l,"2");
    await switchSlot("manual");
    check(j.valueAsNumber===0 && l.valueAsNumber===manualBefore.Lucia,"Manual draft disappeared");
    check(review.disabled && $("cp-status").textContent.toLowerCase().includes("auto"),"unseen invalid slot allowed export");
    await switchSlot("autosave");
    check(l.value==="2" && l.getAttribute("aria-invalid")==="true","invalid draft disappeared");
    target.value="Lucia";$("cp-professional").click();
    check(j.valueAsNumber===-31 && l.valueAsNumber===0,"Lucia-only preset touched Jason");
    await switchSlot("manual");
    review.click(); await wait(()=>!save.hidden);
    const preview=$("cp-review").textContent;
    check(preview.includes("Jason") && preview.includes("Lucia") && preview.split("\n").length===2 && preview.includes("Professional"),"incomplete review " + preview);
    let output=new Uint8Array(), writes=0;
    window.showSaveFilePicker=async ({suggestedName})=>({name:suggestedName,getFile:async()=>new File([output],suggestedName),
        createWritable:async()=>({write:async b=>{writes++;output=Uint8Array.from(b);},close:async()=>{}})});
    save.click(); await wait(()=>$("cp-close").textContent==="Close");
    const result=GarageArchive.open(output,"edited.zip"),before=GarageArchive.open(input,"source.zip");
    const scores={};
    for(const member of result.slots) scores[member.slotId]=CriminalProfile.inspect(await GarageArchive.read(result,member));
    check(writes===1 && scores.manual.Jason===0 && scores.manual.Lucia===manualBefore.Lucia &&
        scores.autosave.Jason===-31 && scores.autosave.Lucia===0,"one verified ZIP with two distinct edits");
    const oldExtra=before.entries.find(e=>e.path==="sce_sys/fixture.bin"), newExtra=result.entries.find(e=>e.path===oldExtra.path);
    const oldBytes=input.subarray(oldExtra.local,oldExtra.localEnd),newBytes=output.subarray(newExtra.local,newExtra.localEnd);
    check(oldBytes.length===newBytes.length && oldBytes.every((v,i)=>newBytes[i]===v),"unrelated ZIP local record changed");
    $("cp-close").click();
    check(VehicleFiles.sourceFor(fingerprint), "expected cached decoded reference");
    for (const inputs of [{reference:"example.zip"}, {files:["SARC0000","memory.dat"]}]) {
        const stored = {key:"model-00675ed7",label:"Chimera",kind:"info",value:"outside",detail:"Registered outside"};
        const paired = {name:"Combined workspace",...inputs,report:{fingerprint,zipped:true,changed:[],
            slots:slots.map(s=>({...s,sections:{cars:{fields:[{...stored}]}}}))}};
        window.__TAURI__.core.invoke = async cmd => {check(cmd==="open_save","unexpected workspace operation");return paired;};
        $("open").click(); await wait(()=>$("source-name").textContent===paired.name && !busy);
        $("criminal-profiles-open").click();await wait(()=>$("criminal-profiles-dialog").open);
        check($("cp-choose").hidden && $("cp-values").hidden && $("cp-hint").textContent.includes("workspace copy"),
            "combined workspace permitted profile editing the cached reference");
        $("cp-close").click();
        $("tabs").querySelector("[data-page=cars]").click();$("stored-vehicles").open=true;
        await wait(()=>!$("vehicle-check-controls").hidden);
        check($("vehicle-check").hidden && !$("stored-vehicle-list").querySelector('[data-remove-vehicle="eligible"]'),
            "cached reference allowed a removal from the wrong workspace");
        const original = VehicleFiles.sourceFor(fingerprint);
        await VehicleRemovalFlow.check(loaded,original);
        check(!VehicleRemovalFlow.inspection(loaded).file,"combined workspace accepted a standalone vehicle file");
        document.dispatchEvent(new CustomEvent("prepare-vehicle-garage",{detail:{slotId:"manual"}}));
        check($("garage-setup").open && $("garage-file").disabled && $("garage-status").textContent.includes("workspace copy"),
            "garage preparation exposed a reference-only export: open=" + $("garage-setup").open + ", disabled=" + $("garage-file").disabled + ", status=" + $("garage-status").textContent);
        $("garage-close").click();
    }
    return scores;
})()"""


def run(story, executable):
    from playwright.sync_api import sync_playwright
    from test_character_window import MOCK
    class Server(http.server.SimpleHTTPRequestHandler):
        def do_GET(self):
            if self.path not in ("/test-fixture", "/test-zip"):
                return super().do_GET()
            raw=story.read_bytes()
            if self.path == "/test-zip":
                output=io.BytesIO()
                with zipfile.ZipFile(output, "w", compression=zipfile.ZIP_STORED) as archive:
                    for name in ("SARC0000", "memory.dat"):
                        archive.writestr(name,raw)
                    archive.writestr("sce_sys/fixture.bin",b"untouched fixture")
                raw=output.getvalue()
            self.send_response(200); self.send_header("Content-Length", str(len(raw))); self.end_headers();self.wfile.write(raw)
        def log_message(self, *_):
            pass
    with http.server.ThreadingHTTPServer(("127.0.0.1",0),partial(Server,directory=str(UI))) as server:
        thread=Thread(target=server.serve_forever,daemon=True);thread.start()
        try:
            with sync_playwright() as pw:
                browser=pw.chromium.launch(executable_path=executable)
                try:
                    for width in (390,1060):
                        page=browser.new_page(viewport={"width":width,"height":780})
                        try:
                            page.add_init_script("(function(){"+MOCK+"})();");page.goto(f"http://127.0.0.1:{server.server_port}")
                            print(width, page.evaluate(SCENARIOS))
                            page.reload()
                            print(width, page.evaluate(ZIP_SCENARIOS))
                        finally:
                            page.close()
                finally:
                    browser.close()
        finally:
            server.shutdown();thread.join()

if __name__ == "__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("story",type=Path);p.add_argument("--chromium")
    a=p.parse_args();run(a.story,a.chromium)

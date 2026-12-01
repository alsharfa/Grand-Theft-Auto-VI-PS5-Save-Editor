;(() => {
    "use strict";
    const maxArchive = 256 * 1024 * 1024;
    const maxMember = 128 * 1024 * 1024;
    const maxStory = 64 * 1024 * 1024;
    const verifiedFiles = new Map();

    function sourceFor(fingerprint) {
        return verifiedFiles.get(fingerprint?.toLowerCase()) || null;
    }

    // Keep the browser File handle only. Each new use still verifies its bytes.
    function rememberSource(file, fingerprint) {
        const key = fingerprint.toLowerCase();
        const first = !verifiedFiles.has(key);
        if (first && verifiedFiles.size >= 2) verifiedFiles.delete(verifiedFiles.keys().next().value);
        verifiedFiles.set(key, file);
        if (first && typeof document !== "undefined")
            document.dispatchEvent(new CustomEvent("vehicle-source-ready", {detail:{fingerprint:key}}));
    }

    function check(condition, message) {
        if (!condition) throw new Error(message);
    }

    async function digest(bytes) {
        check(globalThis.crypto?.subtle, "The secure file identity check is unavailable in this browser.");
        const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
        return Array.from(hash, v => v.toString(16).padStart(2, "0")).join("");
    }

    // A folder containing just one loose story and no companion files has a
    // set fingerprint instead of a raw-file fingerprint (native archive/loose.rs).
    async function singleLooseFingerprint(bytes, slotId, checksum) {
        const role = slotId === "manual" ? "sdimg_SAVEDATASARC0000/SARC0000" :
            slotId === "autosave" ? "sdimg_sce_sdmemory/memory.dat" : "";
        if (!role || !isStory(bytes)) return "";
        const prefix = new TextEncoder().encode("GTA VI loose files v1\0" + role + "\0");
        const frame = new Uint8Array(prefix.length + 8 + 32);
        frame.set(prefix);
        new DataView(frame.buffer).setUint32(prefix.length, bytes.length, true);
        frame.set(Uint8Array.from(checksum.match(/../g), h => Number.parseInt(h, 16)), prefix.length + 8);
        return digest(frame);
    }

    function same(a, b) {
        return a.length === b.length && a.every((v, i) => v === b[i]);
    }

    function isStory(bytes) {
        return bytes.length >= 16 && bytes.length <= maxStory &&
            bytes[0] === 74 && bytes[1] === 83 && bytes[2] === 65 && bytes[3] === 86 &&
            new DataView(bytes.buffer, bytes.byteOffset).getUint32(4, true) === 3;
    }

    // A renamed story can retain its role through its immediate, canonical PS5
    // slot directory. Unknown loose ZIP names cannot establish a slot identity.
    function classify(path) {
        const parts = path.split("/");
        const name = parts.pop(), folder = (parts.pop() || "").toLowerCase();
        const manual = /^(?:sdimg_)?savedata(sarc00(?:0\d|1[0-4]))$/.exec(folder);
        const autosave = /^(?:sdimg_)?sce_sdmemory$/.test(folder);
        if ((!manual && !autosave) || !name || /^chives\./i.test(name) ||
                !/^[^./][^/]*(?:\.jsav|\.dat)$/i.test(name) && name.includes(".")) return null;
        return {name, key: manual ? manual[1] : "memory.dat", slotId: manual ? "manual" : "autosave",
            structured: true, root: parts.join("/")};
    }

    function validateArchive(file) {
        if (file.raw) return;
        check(file.entries.length <= 4096, "This ZIP contains too many entries.");
        let expanded = 0;
        for (const e of file.entries) {
            const parts = e.path.replace(/\/$/, "").split("/");
            const unixMode = new DataView(file.bytes.buffer, file.bytes.byteOffset + e.cur + 38, 4).getUint32(0, true) >>> 16;
            check(!/[\\:\0]/.test(e.path) && parts.every(s => s && s !== "." && s !== "..") &&
                (unixMode & 0xf000) !== 0xa000, "This ZIP contains an unsupported path or link.");
            expanded += e.size;
            check(e.size <= maxMember && expanded <= 512 * 1024 * 1024, "The expanded ZIP exceeds the editor's size limit.");
        }
    }

    function isFixedSidecar(bytes, filename) {
        if (bytes.length < 28) return false;
        const at = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
        const encoder = new TextEncoder(), name = encoder.encode(filename), start = 24 + name.length;
        if (bytes.length < start + 0x170 ||
                !same(bytes.subarray(0, 8), encoder.encode("SLAYER1\0")) || at.getUint32(8, true) !== 1 ||
                at.getUint32(12, true) !== name.length || !same(bytes.subarray(16, 16 + name.length), name) ||
                at.getUint32(start - 4, true) !== 0 || at.getUint32(start - 8, true) !== bytes.length - start) return false;
        const length = at.getUint32(start + 0x1c, true);
        const span = at.getUint32(start + 0x168, true), end = at.getUint32(start + 0x18, true);
        return at.getUint32(start, true) === 0x56415341 && at.getUint32(start + 4, true) === 1 &&
            at.getUint32(start + 8, true) === 1 && at.getUint32(start + 12, true) === 3 &&
            at.getUint32(start + 0x14, true) === 0x170 && at.getUint32(start + 0x16c, true) === 0 &&
            end > 0x170 && end <= span && span <= bytes.length - start && length > 0x170 && (length - 0x170) % 16 !== 0;
    }

    function keepFixedFooter(bytes) {
        if (bytes.length % 16) return bytes;
        let end = bytes.length;
        while (end && bytes[end - 1] === 0) end--;
        check(end >= 4 && bytes[end - 4] === 93 && bytes[end - 3] === 13 &&
            bytes[end - 2] === 10 && bytes[end - 1] === 125 && bytes.length - end <= 16,
            "The edited story has an unexpected terminator.");
        const result = new Uint8Array(end + 5);
        result.set(bytes.subarray(0, end));
        return result;
    }

    function copyName(name, zipped, feature) {
        if (zipped) return name.replace(/\.zip$/i, "") + (feature === "profiles" ? "_profiles_edited.zip" : "_vehicle_edited.zip");
        const dot = name.lastIndexOf(".");
        return dot > 0 ? name.slice(0, dot) + "_edited" + name.slice(dot) : name + "_edited";
    }

    async function open(file, slotId, ctx) {
        check(file && file.size >= 16 && file.size <= maxArchive, "Choose a decoded story file or a ZIP up to 256 MiB.");
        check(["manual", "autosave", "raw"].includes(slotId), "Select one story slot for this edit.");
        check(/^[0-9a-f]{64}$/i.test(ctx?.fingerprint || ""), "Open the original save in the editor again to verify its identity.");
        const bytes = new Uint8Array(await file.arrayBuffer());
        check(bytes.length === file.size, "The selected file changed during the read. Choose the file again.");
        const fingerprint = await digest(bytes), expected = ctx.fingerprint.toLowerCase();
        const matches = fingerprint === expected || (ctx.sourceFiles?.length === 1 &&
            await singleLooseFingerprint(bytes, slotId, fingerprint) === expected);
        check(matches, ctx.sourceFiles?.length
            ? "This workspace combines selected files. Open the individual decoded story file or an exported workspace ZIP, then open this tool again."
            : "This file differs from the open save. Select the exact decoded file or ZIP that is open in the editor.");

        const opened = await openVerified(bytes, file.name, slotId, ctx.feature);
        rememberSource(file, expected);
        return opened;
    }

    // Input here is either fingerprint-checked by open() or produced by pack().
    async function openVerified(bytes, name, slotId, feature) {
        const archive = GarageArchive.open(bytes, name, classify);
        validateArchive(archive);
        const matching = archive.raw ? archive.slots : archive.slots.filter(e => e.slotId === slotId);
        check(matching.length === 1, "The selected story slot cannot be identified uniquely in this ZIP.");
        const entry = matching[0], story = await GarageArchive.read(archive, entry);
        check(isStory(story), "The selected story is packed or uses an unsupported format. Open its decoded JSAV version.");
        let fixedFooter = story.length % 16 !== 0;
        if (!archive.raw && !fixedFooter && entry.structured && entry.path.includes("/")) {
            const dir = entry.path.slice(0, entry.path.lastIndexOf("/") + 1);
            const sidecar = archive.entries.find(e => e.path === dir + "chives.dat");
            if (sidecar) {
                check(!(sidecar.flags & 1) && [0,8].includes(sidecar.method), "The slot sidecar uses an unsupported ZIP format.");
                fixedFooter = isFixedSidecar(await GarageArchive.read(archive, sidecar), entry.key.toUpperCase().startsWith("SARC") ? entry.key.toUpperCase() : "memory.dat");
            }
        }

        const opened = {
            name, outputName:copyName(name, !archive.raw, feature), raw:archive.raw, story, fixedFooter,
            async pack(edited) {
                check(edited instanceof Uint8Array && isStory(edited), "The edited story could not be verified.");
                const desired = fixedFooter ? keepFixedFooter(edited) : edited;
                if (archive.raw) return desired.slice();
                check(bytes.length + desired.length - (entry.localEnd - entry.data) <= maxArchive,
                    "The edited ZIP would exceed the 256 MiB size limit.");
                const result = GarageArchive.replace(archive, entry, desired);
                const reopened = GarageArchive.open(result, name, classify);
                validateArchive(reopened);
                const changed = reopened.entries.find(e => e.path === entry.path);
                check(changed && same(await GarageArchive.read(reopened, changed), desired), "The edited ZIP failed its story read-back.");
                check(reopened.entries.length === archive.entries.length, "The ZIP entry count changed.");
                for (let i = 0; i < archive.entries.length; i++) {
                    const before = archive.entries[i], after = reopened.entries[i];
                    check(before.path === after.path, "A ZIP entry was renamed or reordered.");
                    if (before === entry) continue;
                    check(same(bytes.subarray(before.local, before.localEnd), result.subarray(after.local, after.localEnd)),
                        "An unrelated ZIP entry changed.");
                }
                return result;
            },

            async editSlots(slotIds, transform) {
                check(slotIds.length && slotIds.length === new Set(slotIds).size &&
                    slotIds.every(id => ["manual", "autosave", "raw"].includes(id)) &&
                    (!archive.raw || slotIds.length === 1 && slotIds[0] === slotId),
                    "Select distinct slots from the open save.");
                let output = bytes;
                const expected = new Map();
                for (const id of slotIds) {
                    const target = output === bytes && id === slotId ? opened : await openVerified(output, name, id, feature);
                    const edited = transform(id, target.story);
                    output = await target.pack(edited);
                    expected.set(id, target.fixedFooter ? keepFixedFooter(edited) : edited);
                }
                if (expected.size > 1) {
                    for (const [id, edited] of expected) {
                        const finalSlot = await openVerified(output, name, id, feature);
                        check(same(finalSlot.story, edited), "The completed ZIP failed verification for " + id + ".");
                    }
                }
                return output;
            }
        };
        return opened;
    }

    // Call directly from a user click so Windows WebView2 may show its picker.
    async function save(bytes, opened) {
        check(bytes instanceof Uint8Array && bytes.length > 0 && opened?.outputName, "Prepare the edited copy first.");
        if (typeof globalThis.showSaveFilePicker === "function") {
            let handle;
            try {
                handle = await globalThis.showSaveFilePicker({suggestedName:opened.outputName});
            } catch (error) {
                if (error.name === "AbortError") return {mode:"cancelled"};
                // Some WebView2 origins expose the API but disallow file pickers.
                if (error.name !== "SecurityError" && error.name !== "NotSupportedError") throw error;
            }
            if (handle) {
                const destination = await handle.getFile();
                check(!destination.size, "Choose an unused filename for the edited copy. The selected file already has data.");
                const writer = await handle.createWritable({mode:"exclusive"});
                try {
                    // Another export can claim the selected name while we wait for the writer.
                    check(!(await handle.getFile()).size, "The destination acquired data before writing. Choose a new filename.");
                    await writer.write(bytes);
                    await writer.close();
                } catch (error) {
                    try { await writer.abort(); } catch {}
                    throw error;
                }
                const saved = await handle.getFile();
                check(saved.size === bytes.length && same(new Uint8Array(await saved.arrayBuffer()), bytes),
                    "The copy was written, but reading it back did not match. Choose a new filename and retry.");
                return {mode:"saved", name:handle.name};
            }
        }
        const link = document.createElement("a");
        const url = URL.createObjectURL(new Blob([bytes], {type:opened.raw ? "application/octet-stream" : "application/zip"}));
        link.download = opened.outputName;
        link.href = url;
        document.body.append(link);
        try { link.click(); }
        finally {
            link.remove();
            setTimeout(() => URL.revokeObjectURL(url), 60000);
        }
        return {mode:"download", name:opened.outputName};
    }

    const api = Object.freeze({open, save, sourceFor, rememberSource});
    globalThis.VehicleFiles = api;
    if (typeof module !== "undefined" && module.exports) module.exports = api;
})();

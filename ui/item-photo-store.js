"use strict";

// Store a reduced local copy so a full-size screenshot never enters a game save.
window.ItemPhotoStore = (() => {
    const database = "gta-vi-item-pictures";
    const table = "photos";
    const validKey = /^(?:(?:hat|vehicle|weapon|garment|supply|ammo|part|outfit|catalog:[a-z0-9-]+):[0-9a-f]{8}|weapon:internal:weaponspec_[a-z0-9_]+|hat:shop:[a-z0-9-]+)$/;
    let connection;

    function open() {
        if (!connection) {
            connection = new Promise((resolve, reject) => {
                const req = indexedDB.open(database, 1);
                req.onupgradeneeded = () => req.result.createObjectStore(table);
                req.onerror = () => reject(req.error);
                req.onsuccess = () => {
                    const db = req.result;
                    db.onversionchange = () => { db.close(); connection = undefined; };
                    resolve(db);
                };
            }).catch(err => { connection = undefined; throw err; });
        }
        return connection;
    }

    async function transact(key, mode, op) {
        if (!validKey.test(key)) throw new Error("This item needs an exact catalog identifier.");
        const db = await open();
        return new Promise((resolve, reject) => {
            const tx = db.transaction(table, mode);
            let value = null;
            op(tx.objectStore(table), result => { value = result ?? null; });
            tx.oncomplete = () => resolve(value);
            tx.onerror = tx.onabort = () => reject(tx.error || new Error("Could not access your item pictures."));
        });
    }

    // The revision lives under an array key. Existing editors and saved pictures
    // continue to use the original string key for the image Blob.
    function updateRevision(key, change) {
        return transact(key, "readwrite", (store, setResult) => {
            const revisionKey = ["revision", key];
            const request = store.get(revisionKey);
            request.onsuccess = () => {
                const revision = request.result || { issued: 0, applied: 0 };
                setResult(change(store, revision));
                store.put(revision, revisionKey);
            };
        });
    }

    async function thumbnail(file) {
        if (!(file instanceof Blob) || !file.size || file.size > 32 * 1024 * 1024) {
            throw new Error("Choose a PNG, JPEG or WebP picture up to 32 MB.");
        }
        const head = new Uint8Array(await file.slice(0, 12).arrayBuffer());
        const begins = (offset, bytes) => bytes.every((b, i) => head[offset + i] === b);
        const png = begins(0, [137, 80, 78, 71, 13, 10, 26, 10]);
        const jpg = begins(0, [255, 216, 255]);
        const webp = begins(0, [82, 73, 70, 70]) && begins(8, [87, 69, 66, 80]);
        if (!png && !jpg && !webp) throw new Error("Choose a PNG, JPEG or WebP picture.");
        const img = new Image();
        const url = URL.createObjectURL(file);
        try {
            img.src = url;
            await img.decode().catch(() => { throw new Error("This picture could not be decoded."); });
            const scale = Math.min(1, 1024 / Math.max(img.naturalWidth, img.naturalHeight));
            const canvas = document.createElement("canvas");
            canvas.width = Math.max(1, Math.round(img.naturalWidth * scale));
            canvas.height = Math.max(1, Math.round(img.naturalHeight * scale));
            const context = canvas.getContext("2d");
            context.drawImage(img, 0, 0, canvas.width, canvas.height);
            return await new Promise((resolve, reject) => canvas.toBlob(
                data => data ? resolve(data) : reject(new Error("Could not save this picture.")), "image/webp", 0.9));
        } finally {
            URL.revokeObjectURL(url);
        }
    }

    return Object.freeze({
        async keys() {
            const db = await open();
            return new Promise((resolve,reject) => {
                const request = db.transaction(table,"readonly").objectStore(table).getAllKeys();
                request.onsuccess = () => resolve(request.result.filter(key => typeof key === "string"));
                request.onerror = () => reject(request.error);
            });
        },
        get: key => transact(key, "readonly", (store, setResult) => {
            const request = store.get(key);
            request.onsuccess = () => setResult(request.result);
        }),
        async put(key, file) {
            // Reserve before decoding. A bad replacement cannot supersede an
            // earlier valid choice, even if that choice is still decoding.
            const order = await updateRevision(key, (_store, revision) => ++revision.issued);
            const image = await thumbnail(file);
            await updateRevision(key, (store, revision) => {
                if (order > revision.applied) {
                    store.put(image, key);
                    revision.applied = order;
                }
            });
        },
        remove: key => updateRevision(key, (store, revision) => {
            store.delete(key);
            revision.applied = ++revision.issued;
        })
    });
})();

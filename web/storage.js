const name = "adventure-player";

export function openPlayer() {
    return new Promise((resolve, reject) => {
        const request = indexedDB.open(name, 1);
        request.onupgradeneeded = () => request.result.createObjectStore("images");
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => reject(request.error);
    });
}

export function readPlayer(db) {
    return new Promise((resolve, reject) => {
        const tx = db.transaction("images");
        const request = tx.objectStore("images").get("player");
        tx.oncomplete = () => resolve(request.result);
        tx.onabort = () => reject(tx.error);
    });
}

export function savePlayer(db, image) {
    return new Promise((resolve, reject) => {
        const tx = db.transaction("images", "readwrite", { durability: "strict" });
        tx.objectStore("images").put(image, "player");
        tx.oncomplete = resolve;
        tx.onabort = () => reject(tx.error);
    });
}

export function withPlayer(action) {
    return navigator.locks.request(name, { ifAvailable: true }, async lock => {
        if (!lock) throw new Error("Close the other Adventure session and try again.");
        const db = await openPlayer();
        try {
            return await action(db, await readPlayer(db));
        } finally {
            db.close();
        }
    });
}

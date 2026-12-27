type Store = "cache" | "playback";
let connection: Promise<IDBDatabase> | undefined;
function database() {
    if (!connection) {
        connection = new Promise<IDBDatabase>((resolve, reject) => {
            const request = indexedDB.open("lumio-local-data", 1);
            request.onupgradeneeded = () => {
                request.result.createObjectStore("cache", { keyPath: "id" });
                request.result.createObjectStore("playback", { keyPath: "id" });
            };
            request.onerror = () => reject(request.error);
            request.onsuccess = () => {
                const db = request.result;
                db.onversionchange = () => { db.close(); connection = undefined; };
                resolve(db);
            };
        }).catch((error) => { connection = undefined; throw error; });
    }
    return connection;
}

export async function readLocal<T>(store: Store, id: string): Promise<T | undefined> {
    const db = await database();
    return new Promise((resolve, reject) => {
        const request = db.transaction(store).objectStore(store).get(id);
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => reject(request.error);
    });
}

export async function listLocal<T>(store: Store): Promise<T[]> {
    const db = await database();
    return new Promise((resolve, reject) => {
        const request = db.transaction(store).objectStore(store).getAll();
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => reject(request.error);
    });
}

export async function updateLocal<T extends { id: string }>(store: Store, id: string, update: (previous?: T) => T) {
    const db = await database();
    return new Promise<T>((resolve, reject) => {
        const transaction = db.transaction(store, "readwrite");
        const object = transaction.objectStore(store);
        const request = object.get(id);
        let value: T;
        request.onsuccess = () => {
            try {
                value = update(request.result);
                object.put(value);
            } catch (error) {
                transaction.abort();
                reject(error);
            }
        };
        transaction.oncomplete = () => resolve(value);
        transaction.onabort = () => reject(transaction.error || new Error("Не удалось сохранить данные."));
    });
}

export async function deleteLocal(store: Store, ids: string[]) {
    const db = await database();
    return new Promise<void>((resolve, reject) => {
        const transaction = db.transaction(store, "readwrite");
        const object = transaction.objectStore(store);
        ids.forEach((id) => object.delete(id));
        transaction.oncomplete = () => resolve();
        transaction.onabort = () => reject(transaction.error);
    });
}

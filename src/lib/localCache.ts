import { deleteLocal, listLocal, readLocal, updateLocal } from "./localData";

interface CacheEntry<T> { id: string; value: T; expires: number; saved: number; }
const pending = new Map<string, Promise<unknown>>();
const DAY = 24 * 60 * 60 * 1000;

async function save<T>(id: string, value: T, ttl: number) {
    try {
        await updateLocal<CacheEntry<T>>("cache", id, () => ({ id, value, expires: Date.now() + ttl, saved: Date.now() }));
        const entries = await listLocal<CacheEntry<unknown>>("cache");
        const group = entries.filter((entry) => entry.id.startsWith("poster:") === id.startsWith("poster:"));
        const limit = id.startsWith("poster:") ? 100 : 400;
        if (group.length > limit) await deleteLocal("cache", group.sort((a, b) => b.saved - a.saved).slice(limit).map((entry) => entry.id));
    } catch { /* the network result still works */ }
}

export async function cachedLoad<T>(id: string, load: () => Promise<T>, ttl = 15 * 60 * 1000, force = false, onCached?: () => void): Promise<T> {
    const cached = await readLocal<CacheEntry<T>>("cache", id).catch(() => undefined);
    if (!force && cached && cached.expires > Date.now()) { onCached?.(); return cached.value; }
    let request = pending.get(id) as Promise<T> | undefined;
    if (!request) {
        request = Promise.resolve().then(load).then(async (value) => { await save(id, value, ttl); return value; });
        pending.set(id, request);
        const done = () => { if (pending.get(id) === request) pending.delete(id); };
        void request.then(done, done);
    }
    if (cached && !force) { onCached?.(); void request.catch(() => {}); return cached.value; }
    try { return await request; }
    catch (error) { if (cached) { onCached?.(); return cached.value; } throw error; }
}

const unavailable = new Set<string>();
export async function cachedPoster(url: string): Promise<Blob | undefined> {
    const id = "poster:" + url;
    const cached = await readLocal<CacheEntry<Blob>>("cache", id).catch(() => undefined);
    return cached?.value;
}

export async function rememberPoster(url: string) {
    if (unavailable.has(url) || await cachedPoster(url)) return;
    try {
        await cachedLoad("poster:" + url, async () => {
            const response = await fetch(url, { credentials: "omit" });
            if (!response.ok || !response.headers.get("content-type")?.startsWith("image/")) throw new Error("Poster unavailable");
            const blob = await response.blob();
            if (blob.size > 2 * 1024 * 1024) throw new Error("Poster too large");
            return blob;
        }, 30 * DAY);
    } catch { unavailable.add(url); }
}

import type { LibraryRecord, LibraryStatus } from "./media";

const statuses: Record<string, LibraryStatus> = {
    "watching": "watching", "1": "watching", "completed": "completed", "2": "completed",
    "on-hold": "on_hold", "on hold": "on_hold", "on_hold": "on_hold", "3": "on_hold",
    "dropped": "dropped", "4": "dropped", "plan to watch": "planned", "plan_to_watch": "planned",
    "planned": "planned", "6": "planned",
};

function normalize(text: string) { return text.trim().toLowerCase().replace(/[\s-]+/g, "_"); }
function record(fields: Record<string, string>): LibraryRecord | null {
    const id = (fields.series_animedb_id || fields.mal_id || fields.shikimori_id || fields.anime_id || fields.id || "").trim();
    const type = normalize(fields.media_type || fields.type || "anime");
    const tmdb = (fields.tmdb_id || "").trim();
    if (["movie", "tv", "series"].includes(type) && !tmdb && !fields.mal_id && !fields.series_animedb_id && !fields.shikimori_id) return null;
    const media = type === "movie" && tmdb ? "movie" : ["tv", "series"].includes(type) && tmdb ? "series" : "anime";
    const title = (fields.series_title || fields.title || fields.name || "").trim();
    const identifier = media === "anime" && /^\d+$/.test(id) ? id : tmdb && /^\d+$/.test(tmdb) ? "tmdb:" + (media === "movie" ? "movie" : "tv") + ":" + tmdb : "";
    if (!identifier || !title) return null;
    const watched = Math.min(5000, Math.max(0, Math.floor(Number(fields.my_watched_episodes || fields.watched_episodes || fields.progress) || 0)));
    const rating = Number(fields.my_score || fields.score || fields.rating);
    const status = (fields.my_status || fields.status || "").trim().toLowerCase();
    return {
        id: identifier, type: media, title, status: statuses[status] || statuses[normalize(status)] || "planned",
        user_rating: Number.isFinite(rating) && rating >= 1 && rating <= 10 ? rating : null,
        ...(media === "anime" ? { shikimori_id: id } : {}),
        // MAL reports a count, not the elapsed viewing time.
        ...{ watched_episodes: Array.from({ length: watched }, (_, i) => i + 1),
            total_episodes: Number(fields.series_episodes || fields.episodes) || 0, updated_at: Date.now() },
    };
}

function parseCsv(text: string): string[][] {
    const first = text.split(/\r?\n/, 1)[0];
    const delimiter = first.includes(";") && !first.includes(",") ? ";" : ",";
    let field = "", quoted = false;
    const rows: string[][] = [];
    let row: string[] = [];
    const append = () => { row.push(field); field = ""; };
    for (let i = 0; i < text.length; i++) {
        const c = text[i];
        if (c === '"') {
            if (quoted && text[i + 1] === '"') { field += '"'; i++; }
            else quoted = !quoted;
        } else if (!quoted && c === delimiter) append();
        else if (!quoted && (c === "\n" || c === "\r")) {
            if (c === "\r" && text[i + 1] === "\n") i++;
            append(); if (row.some(Boolean)) rows.push(row); row = [];
        } else field += c;
    }
    if (quoted) throw new Error("CSV содержит незакрытое поле.");
    append(); if (row.some(Boolean)) rows.push(row);
    return rows;
}

export function parseExternalImport(text: string, filename: string) {
    text = text.replace(/^\uFEFF/, "");
    const fields: Record<string, string>[] = [];
    if (/\.xml$/i.test(filename)) {
        if (/<!DOCTYPE/i.test(text)) throw new Error("XML с внешними сущностями не поддерживается.");
        const doc = new DOMParser().parseFromString(text, "application/xml");
        if (doc.querySelector("parsererror") || !doc.documentElement.matches("myanimelist, animelist")) throw new Error("Некорректный экспорт MAL XML.");
        for (const anime of Array.from(doc.querySelectorAll("anime"))) {
            fields.push(Object.fromEntries(Array.from(anime.children, (node) => [normalize(node.localName), node.textContent || ""])));
        }
    } else if (/\.csv$/i.test(filename)) {
        const rows = parseCsv(text);
        const headers = rows.shift()?.map(normalize) || [];
        if (!headers.some((key) => ["id","mal_id","shikimori_id","anime_id","tmdb_id","series_animedb_id"].includes(key))) throw new Error("В CSV нужен столбец ID тайтла.");
        for (const row of rows) fields.push(Object.fromEntries(headers.map((key, index) => [key, row[index] || ""])));
    } else throw new Error("Поддерживаются MAL XML и CSV.");
    if (fields.length > 20000) throw new Error("Список слишком большой.");
    const records = fields.map(record).filter((value): value is LibraryRecord => value !== null);
    if (!records.length) throw new Error("В файле нет записей с поддерживаемым ID и названием.");
    return { records, skipped: fields.length - records.length };
}

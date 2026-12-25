/** @param {Record<string, unknown> | object} item */
export function titleAliases(item) {
    const value = (key) => String(item[key] ?? "").trim().toLowerCase();
    const id = value("id");
    const aliases = new Set(id && !/^\d+$/.test(id) ? ["id:" + id] : []);
    const number = (input) => /^\d+$/.test(input) ? input.replace(/^0+(?=\d)/, "") : "";
    const add = (prefix, identifier) => { if (identifier) aliases.add(prefix + identifier); };
    const tmdb = /^tmdb:(?:(movie|tv|series):)?(\d+)$/.exec(id);
    const type = value("media_type") || value("type");
    const tmdbType = tmdb?.[1] || type;
    const scoped = tmdbType === "movie" ? "movie" : ["tv", "series"].includes(tmdbType) ? "tv" : "";
    if (tmdb && scoped) aliases.delete("id:" + id);
    if (scoped) add("tmdb:" + scoped + ":", number(tmdb?.[2] || value("tmdb_id")));
    const shiki = /^(?:shiki(?:mori)?[:/_-])(\d+)$/.exec(id);
    if (scoped && number(id) && !value("tmdb_id")) add("legacy:" + scoped + ":", number(id));
    const numericAnime = !scoped && (type === "anime" || !type) ? number(id) : "";
    add("shiki:", number(value("shikimori_id")) || number(shiki?.[1] || "") || numericAnime);
    const imdb = value("imdb_id") || /^(?:imdb:)?(tt\d+)$/.exec(id)?.[1];
    if (imdb && /^tt\d+$/.test(imdb)) add("imdb:", imdb);
    add("kp:", number(value("kinopoisk_id") || /^kinopoisk:(\d+)$/.exec(id)?.[1] || ""));
    if (!aliases.size && id) add("id:", id);
    return aliases;
}

/** @template {object} T @param {T[]} records @returns {T[]} */
export function uniqueTitles(records) {
    const groups = new Map();
    const result = new Map();
    for (const record of records) {
        const keys = titleAliases(record);
        const overlaps = [...new Set([...keys].map((key) => groups.get(key)).filter(Boolean))];
        let newest = record;
        for (const group of overlaps) {
            for (const key of group.keys) keys.add(key);
            // Equal timestamps leave the last submitted record authoritative.
            if (Number(group.record.updated_at || 0) > Number(newest.updated_at || 0)) newest = group.record;
            result.delete(group);
        }
        if (overlaps.length) {
            const merged = { ...newest };
            for (const { record: previous } of overlaps) {
                for (const field of ["shikimori_id", "tmdb_id", "imdb_id", "kinopoisk_id", "poster_url", "title", "description"]) {
                    if (!merged[field] && previous[field]) merged[field] = previous[field];
                }
            }
            newest = merged;
        }
        const group = { keys, record: newest };
        for (const key of keys) groups.set(key, group);
        result.set(group, newest);
    }
    return [...result.values()];
}

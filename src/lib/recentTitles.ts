import { titleAliases } from "./libraryIdentity.js";
import type { MediaItem } from "./media";

const key = "lumio:recent-titles-v1";
export interface RecentTitle extends MediaItem {
    catalogKey?: string;
    openedAt: number;
}

export function recentTitles(): RecentTitle[] {
    try {
        const value = JSON.parse(localStorage.getItem(key) || "[]");
        return Array.isArray(value) ? value.filter((item) => item && item.id != null) : [];
    } catch {
        return [];
    }
}

export function rememberTitle(item: MediaItem, catalogKey?: string) {
    try {
        const aliases = titleAliases(item);
        const previous = recentTitles().filter((entry) => ![...titleAliases(entry)].some((alias) => aliases.has(alias)));
        const entry: RecentTitle = {
            id: item.id, title: item.title || item.russian || item.name,
            type: item.type, media_type: item.media_type, poster_url: item.poster_url || item.poster || item.image || item.coverUrl,
            shikimori_id: item.shikimori_id, imdb_id: item.imdb_id, kinopoisk_id: item.kinopoisk_id,
            score: item.score, catalogKey, openedAt: Date.now(),
        };
        localStorage.setItem(key, JSON.stringify([entry, ...previous].slice(0, 100)));
    } catch {
        // Playback remains available even if local storage is full.
    }
}

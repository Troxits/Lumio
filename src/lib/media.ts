export type MediaType = "anime" | "series" | "movie" | "other";
export type ProviderScope = Exclude<MediaType, "movie">;

export const contentFilters = [
    { id: "all", label: "Все" },
    { id: "anime", label: "Аниме" },
    { id: "series", label: "Сериалы и фильмы" },
] as const;
export type ContentFilter = typeof contentFilters[number]["id"];

export interface Episode {
    number: number;
    title?: string;
    link?: string;
}

export interface Season {
    number: number;
    title?: string;
    episode_count?: number;
    episodes?: Episode[];
    embed_url?: string;
}

export interface MediaItem {
    id: string | number;
    title?: string;
    russian?: string;
    name?: string;
    romaji?: string;
    type?: string;
    media_type?: string;
    image?: string;
    poster?: string;
    poster_url?: string;
    coverUrl?: string;
    description?: string | null;
    score?: string | number;
    tags?: string[];
    year?: string;
    imdb_id?: string;
    kinopoisk_id?: string;
    shikimori_id?: string;
    externals?: { imdb?: string | null };
    seasons?: Season[];
    episodes?: number | Episode[];
    episodes_aired?: number;
    nsfw?: boolean;
    rating?: string;
}

export interface RelatedTitle extends MediaItem {
    relation?: string;
}

export interface UpcomingRelease {
    nextAt?: string;
    episode?: number;
    season?: number;
    airedCount?: number;
}

export interface StreamSource {
    id?: string;
    title?: string;
    source?: string;
    type?: string;
    season?: number;
    link?: string;
    embed_url?: string | null;
    voices?: StreamSource[];
    seasons?: Season[];
    episodes?: Episode[];
}

export interface PlaybackRequest {
    id: string;
    media: MediaType;
    metadata: MediaItem;
    season: number;
    episode: number;
    forceRefresh?: boolean;
}

export const libraryStatuses = [
    { id: "planned", label: "Запланировано" },
    { id: "watching", label: "Смотрю" },
    { id: "completed", label: "Просмотрено" },
    { id: "dropped", label: "Брошено" },
    { id: "on_hold", label: "Отложено" },
] as const;

export type LibraryStatus = typeof libraryStatuses[number]["id"];
export interface LibraryRecord extends MediaItem {
    status: LibraryStatus;
    user_rating?: number | null;
}

export function mediaType(item: MediaItem, fallback: MediaType = "other"): MediaType {
    const id = String(item.id);
    if (item.media_type === "movie" || item.type === "movie" || id.startsWith("tmdb:movie:")) return "movie";
    if (["tv", "series"].includes(item.media_type ?? item.type ?? "") || id.startsWith("tmdb:tv:")) return "series";
    if (item.type === "anime" || item.media_type === "anime") return "anime";
    if (fallback === "other" && /^\d+$/.test(id)) return "anime";
    return fallback;
}

export function matchesContent(item: MediaItem, filter: ContentFilter): boolean {
    if (filter === "all") return true;
    const fallback = /^(tmdb|rezka):/.test(String(item.id)) ? "series" : "other";
    const type = mediaType(item, fallback);
    return filter === "anime" ? type === "anime" : type === "series" || type === "movie";
}

export function providerScope(media: MediaType): ProviderScope {
    return media === "movie" ? "series" : media;
}

export function watchPath(item: MediaItem, fallback: MediaType = "other", catalog?: string): string {
    const query = new URLSearchParams({ media: mediaType(item, fallback), resume: "1" });
    if (catalog) query.set("catalog", catalog);
    return "#/watch/" + encodeURIComponent(String(item.id)) + "/1?" + query;
}

export function mediaTitle(item: MediaItem): string {
    return item.title || item.russian || item.name || "Без названия";
}

export function httpsUrl(value: unknown): string {
    if (typeof value !== "string" || !value) return "";
    try {
        const url = new URL(value.startsWith("//") ? "https:" + value : value);
        return url.protocol === "https:" && !url.username && !url.password ? url.href : "";
    } catch {
        return "";
    }
}

export function posterUrl(item: MediaItem): string {
    return httpsUrl(item.poster_url) || httpsUrl(item.poster) || httpsUrl(item.image) || httpsUrl(item.coverUrl);
}

export function errorText(error: unknown): string {
    return error instanceof Error ? error.message : String(error);
}

export function positiveInteger(value: unknown, fallback = 1): number {
    const number = Number(value);
    return Number.isSafeInteger(number) && number > 0 ? number : fallback;
}

function sourceSeason(source: StreamSource): number | undefined {
    const season = source.season ?? /(?:сезон|season)\s+(\d+)/iu.exec(source.title ?? "")?.[1];
    return positiveInteger(season, 0) || undefined;
}

export function seasonChoices(metadata: MediaItem | null, sources: StreamSource[]): Season[] {
    const byNumber = new Map<number, Season>();
    for (const season of metadata?.seasons ?? []) {
        if (positiveInteger(season.number, 0)) byNumber.set(season.number, season);
    }
    for (const source of sources) {
        for (const season of source.seasons ?? []) {
            if (positiveInteger(season.number, 0)) byNumber.set(season.number, { ...season, ...byNumber.get(season.number) });
        }
        const number = sourceSeason(source);
        if (number && !byNumber.has(number)) byNumber.set(number, { number, title: source.title });
    }
    return [...byNumber.values()].sort((a, b) => a.number - b.number);
}

export function episodeChoices(
    metadata: MediaItem | null, sources: StreamSource[], season: number, current: number,
): Episode[] {
    const byNumber = new Map<number, Episode>();
    const details = metadata?.seasons?.find((item) => item.number === season);
    const useTitleEpisodes = season === 1 || (!metadata?.seasons?.length && seasonChoices(metadata, sources).length <= 1);
    const count = details?.episode_count ||
        (useTitleEpisodes ? metadata?.episodes_aired || metadata?.episodes : 0);
    if (typeof count === "number") {
        for (let number = 1; number <= Math.min(count, 5000); number++) byNumber.set(number, { number });
    }
    const add = (episodes?: number | Episode[]) => {
        if (Array.isArray(episodes)) {
            for (const episode of episodes) {
                if (positiveInteger(episode.number, 0)) byNumber.set(episode.number, episode);
            }
        }
    };
    add(details?.episodes ?? (useTitleEpisodes ? metadata?.episodes : undefined));
    for (const source of sources) {
        const number = sourceSeason(source);
        if (number && number !== season) continue;
        if (source.seasons?.length) {
            add(source.seasons.find((item) => item.number === season)?.episodes);
        } else {
            add(source.episodes);
            for (const voice of source.voices ?? []) add(voice.episodes);
        }
    }
    if (!byNumber.has(current)) byNumber.set(current, { number: current });
    return [...byNumber.values()].sort((a, b) => a.number - b.number);
}

export interface PlaybackSource {
    id: string;
    label: string;
    url: string;
    kind: "embed" | "hls" | "video";
}

export function playbackSources(sources: StreamSource[], season: number, episode: number): PlaybackSource[] {
    const result: PlaybackSource[] = [];
    function add(id: string, label: string, value: string | null | undefined, embed: boolean) {
        const url = httpsUrl(value);
        if (!url || result.some((item) => item.url === url)) return;
        const path = new URL(url).pathname;
        const kind = /\.m3u8$/i.test(path) ? "hls" : /\.(mp4|webm|ogv)$/i.test(path) ? "video" : "embed";
        if (!embed && kind === "embed") return;
        result.push({ id, label, url, kind });
    }
    for (const [index, source] of sources.entries()) {
        const number = sourceSeason(source);
        if (number && number !== season) continue;
        const group = source.seasons?.find((item) => item.number === season);
        if (source.seasons?.length && !group) continue;
        const label = source.source || source.title || "Источник " + (index + 1);
        const id = source.id || String(index);
        const episodes = group?.episodes ?? source.episodes;
        const direct = episodes?.find((item) => item.number === episode)?.link;
        add(id + ":episode", label, direct, source.type === "embed");
        for (const [voiceIndex, voice] of (source.voices ?? []).entries()) {
            const link = voice.episodes?.length
                ? voice.episodes.find((item) => item.number === episode)?.link
                : voice.embed_url;
            add(id + ":voice:" + (voice.id ?? voiceIndex), "Озвучка · " + (voice.title || voice.source || "По умолчанию"), link, true);
        }
        if (!source.voices?.length && !direct) {
            add(id, label, group?.embed_url ?? source.embed_url ?? source.link, source.type !== "video");
        }
    }
    return result;
}

/** Older JavaScript packs still read the selected season and episode from the first entries. */
export function playbackMetadata(request: PlaybackRequest): MediaItem {
    const metadata = request.metadata;
    const seasons = metadata.seasons ?? [];
    const selected = seasons.find((season) => season.number === request.season);
    const episodes = Array.isArray(metadata.episodes) ? metadata.episodes : [];
    return {
        ...metadata,
        type: request.media,
        seasons: [{ ...selected, number: request.season }, ...seasons.filter((season) => season !== selected)],
        episodes: [{ number: request.episode }, ...episodes.filter((episode) => episode.number !== request.episode)],
    };
}

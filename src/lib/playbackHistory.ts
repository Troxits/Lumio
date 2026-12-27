import { listLocal, updateLocal } from "./localData";
import { titleAliases } from "./libraryIdentity.js";
import { mediaTitle, mediaType, type MediaItem, type MediaType } from "./media";

export interface PlaybackRecord {
    id: string;
    titleId: string;
    aliases: string[];
    item: MediaItem;
    catalogKey?: string;
    media: MediaType;
    season: number;
    episode: number;
    position: number;
    duration: number;
    seconds: number;
    completed: boolean;
    updatedAt: number;
}

function identity(item: MediaItem) {
    const aliases = [...titleAliases(item)];
    return aliases.find((key) => /^(shiki:|tmdb:)/.test(key)) || aliases[0] || String(item.id);
}

let playbackWrites = Promise.resolve();

export async function playbackHistory() {
    await playbackWrites.catch(() => {});
    return listLocal<PlaybackRecord>("playback").catch(() => []);
}

export function recordsForTitle(records: PlaybackRecord[], item: MediaItem) {
    const aliases = titleAliases(item);
    return records.filter((record) => record.titleId === identity(item) || record.aliases?.some((key) => aliases.has(key)));
}

export async function resumeRecord(item: MediaItem, season?: number, episode?: number) {
    return recordsForTitle(await playbackHistory(), item)
        .filter((record) => (season === undefined || record.season === season) && (episode === undefined || record.episode === episode))
        .sort((a, b) => b.updatedAt - a.updatedAt)[0];
}

export class PlaybackSession {
    private seconds = 0;
    private previousPosition = 0;
    private previousWall = 0;
    private position = 0;
    private duration = 0;
    private completed = false;
    private completionOverride: boolean | undefined;
    private autoMark = true;
    private playing = false;
    private lastSave = 0;
    private dirty = false;
    private readonly base: PlaybackRecord;
    private closed = false;

    constructor(item: MediaItem, type: MediaType, season: number, episode: number, catalogKey?: string, previous?: PlaybackRecord) {
        const titleId = identity({ ...item, type });
        const compact: MediaItem = {
            id: item.id, title: mediaTitle(item), type, media_type: item.media_type,
            poster_url: item.poster_url || item.poster || item.image || item.coverUrl,
            shikimori_id: item.shikimori_id, imdb_id: item.imdb_id, kinopoisk_id: item.kinopoisk_id,
            tags: item.tags || [],
        };
        this.position = previous?.completed ? 0 : previous?.position || 0;
        this.previousPosition = this.position;
        this.duration = previous?.duration || 0;
        this.completed = previous?.completed || false;
        this.base = {
            id: previous?.id || JSON.stringify([titleId, season, episode]), titleId,
            aliases: [...titleAliases({ ...item, type })], item: compact, catalogKey, media: mediaType(compact, type),
            season, episode, position: 0, duration: 0, seconds: 0, completed: false, updatedAt: Date.now(),
        };
    }

    get resumeAt() { return this.position; }
    get isCompleted() { return this.completed; }

    markCompleted(value: boolean) {
        if (this.closed) return;
        this.completed = value;
        this.completionOverride = value;
        this.autoMark = value;
        this.dirty = true;
        this.flush();
    }

    setPlaying(playing: boolean) {
        if (this.closed) return;
        this.playing = playing;
        this.previousWall = 0;
        if (!playing) this.flush();
    }

    setDuration(duration: number) {
        if (Number.isFinite(duration) && duration > 0) this.duration = duration;
    }

    sample(position: number) {
        if (this.closed || !Number.isFinite(position) || position < 0) return;
        const now = performance.now();
        const wall = (now - this.previousWall) / 1000;
        const delta = position - this.previousPosition;
        if (this.playing && this.previousWall && wall > 0 && wall <= 15 && delta > 0 && delta <= wall + 2.5) {
            this.seconds += Math.min(delta, wall);
        }
        this.previousWall = now;
        this.previousPosition = this.position = position;
        this.dirty = true;
        if (this.duration > 0 && position / this.duration < 0.9) this.autoMark = true;
        if (this.autoMark && !this.completed && this.playing && this.duration > 0 && position / this.duration >= 0.9) {
            this.markCompleted(true);
        }
        if (now - this.lastSave > 10000) { this.lastSave = now; this.flush(); }
    }

    accountManual(seconds: number) {
        if (this.closed || !Number.isFinite(seconds) || seconds <= 0) return;
        this.seconds += seconds;
        this.dirty = true;
        const now = performance.now();
        if (now - this.lastSave > 10000) { this.lastSave = now; this.flush(); }
    }

    ended() {
        this.markCompleted(true);
        this.setPlaying(false);
    }

    flush() {
        if (!this.dirty && this.seconds <= 0) return;
        const seconds = this.seconds;
        const completionOverride = this.completionOverride;
        this.completionOverride = undefined;
        this.seconds = 0;
        this.dirty = false;
        const snapshot = { ...this.base, position: this.position, duration: this.duration, completed: this.completed, updatedAt: Date.now() };
        playbackWrites = playbackWrites.catch(() => {}).then(async () => {
            try {
                await updateLocal<PlaybackRecord>("playback", snapshot.id, (previous) => ({
                    ...snapshot, seconds: (previous?.seconds || 0) + seconds, completed: completionOverride ?? Boolean(previous?.completed || snapshot.completed),
                }));
            } catch { this.seconds += seconds; this.completionOverride ??= completionOverride; this.dirty = true; }
        });
    }

    close() { this.playing = false; this.flush(); this.closed = true; }
}

export function formatWatchTime(seconds: number) {
    const minutes = Math.floor(Math.max(0, seconds) / 60);
    return Math.floor(minutes / 60) + " ч " + minutes % 60 + " мин";
}

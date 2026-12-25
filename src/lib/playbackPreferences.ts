import type { PlaybackSource } from "./media";

const key = "lumio:playback-preferences-v1";
export interface PlaybackPreferences {
    voice: string;
    autoNext: boolean;
}

export function readPlaybackPreferences(): PlaybackPreferences {
    try {
        const value = JSON.parse(localStorage.getItem(key) || "{}");
        return { voice: typeof value?.voice === "string" ? value.voice : "", autoNext: value?.autoNext === true };
    } catch {
        return { voice: "", autoNext: false };
    }
}

export function savePlaybackPreferences(value: PlaybackPreferences) {
    localStorage.setItem(key, JSON.stringify(value));
}

export function preferredSource(sources: PlaybackSource[], selected: string, voice: string) {
    const normalize = (label: string) => label.trim().toLocaleLowerCase();
    return sources.find((item) => item.id === selected) ??
        (voice.trim() ? sources.find((item) => normalize(item.label) === normalize(voice)) : undefined) ??
        sources[0];
}

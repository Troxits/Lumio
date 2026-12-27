import { cachedLoad } from "./localCache";
import { invoke } from "@tauri-apps/api/tauri";
import { localLibrary } from "./localLibrary.js";
import { derived, get, writable } from "svelte/store";
import { errorText, httpsUrl, playbackMetadata, type ContentFilter, type LibraryRecord, type LibraryStatus, type MediaItem,
    type PlaybackRequest, type ProviderScope, type RelatedTitle, type StreamSource, type UpcomingRelease } from "./media";

function hasTauriIpc() {
    return typeof window !== "undefined" &&
        typeof (window as Window & { __TAURI_IPC__?: unknown }).__TAURI_IPC__ === "function";
}

async function safeInvoke<T = void>(command: string, args?: Record<string, unknown>): Promise<T> {
    if (!hasTauriIpc()) {
        throw new Error("Служба плагинов недоступна. Откройте Lumio в приложении Tauri.");
    }
    return invoke<T>(command, args);
}

// Keep a route's exit behind any in-flight enter, including calls from older plugin packs.
let windowCommands = Promise.resolve();
let pendingFullscreen: { on: boolean; request: Promise<void> } | undefined;

export function setPlayerWindowFullscreen(on: boolean): Promise<void> {
    if (!hasTauriIpc()) return Promise.resolve();
    if (pendingFullscreen?.on === on) return pendingFullscreen.request;
    const request = windowCommands.then(async () => {
        const { appWindow } = await import("@tauri-apps/api/window");
        await appWindow.setFullscreen(on);
    });
    pendingFullscreen = { on, request };
    windowCommands = request.catch(() => {});
    const clear = () => {
        if (pendingFullscreen?.request === request) pendingFullscreen = undefined;
    };
    void request.then(clear, clear);
    return request;
}

export interface CatalogQuery {
    search?: string;
    section: "popular" | "ongoing";
    status?: "ongoing";
}

export interface CatalogProvider {
    getCatalog(query: CatalogQuery): Promise<MediaItem[]>;
    getDetailsMeta(id: string, media?: "movie" | "tv"): Promise<MediaItem>;
    getRelated?(id: string, media?: "movie" | "tv"): Promise<RelatedTitle[]>;
    getSimilar?(id: string, media?: "movie" | "tv"): Promise<MediaItem[]>;
    getUpcoming?(id: string): Promise<UpcomingRelease>;
    refreshOngoings?(): Promise<MediaItem[]>;
}

export interface StreamProvider {
    prefetch?(id: string): Promise<unknown>;
    getStreams(id: string, metadata: MediaItem, request: PlaybackRequest): Promise<StreamSource[]>;
}

interface FeedQuery {
    page: number;
    desiredCount: number;
    excludeIds: Array<string | number>;
    contentType?: ContentFilter;
}

export interface FeedItem {
    anime: MediaItem;
    match_score?: number;
    reason?: string;
}

interface AiProvider {
    generateFeed?(query: FeedQuery): Promise<{ items: FeedItem[]; next_page?: number | null }>;
}

interface LibraryProvider {
    list(): Promise<LibraryRecord[]>;
    upsert(fields: Partial<LibraryRecord>): Promise<LibraryRecord>;
    remove(id: string): Promise<unknown>;
    bulkUpdate?(ids: string[], changes: Partial<LibraryRecord>, remove?: boolean): Promise<number>;
    importJson?(text: string): Promise<{ added: number; updated: number; skipped: number; total: number }>;
    exportJson?(): Promise<string>;
    getFiltered(filter: { status?: LibraryStatus; search?: string }): Promise<LibraryRecord[]>;
}

interface PlayerProgress {
    saveProgress(id: string, positionSec: number, durationSec: number): Promise<void>;
    loadProgress(id: string): Promise<{ positionSec: number; durationSec: number; ratio: number } | null>;
}

export interface PluginPage {
    id: string;
    pluginId: string;
    title: string;
    badge?: string;
    url?: string;
    action?: () => void | Promise<void>;
    render?: SettingsRenderer;
}

export interface InstalledPlugin {
    id: string;
    name: string;
    version: string;
    enabled: boolean;
    sha256?: string;
}

type Cleanup = () => void;
type SettingsRenderer = (mount: HTMLElement) => Cleanup | void;
type IntentHandler = (payload: unknown) => void | Promise<void>;
type PlayerMessageHandler = (data: Record<string, unknown>) => void;
type Phase = "activating" | "active" | "disposed";

export interface SourceRating { source: string; score: number | null; }
export interface RatingProvider { getRatings(item: MediaItem): Promise<SourceRating[]>; }
export type SkipKind = "op" | "ed" | "recap";
export interface SkipMarker { kind: SkipKind; start: number; end: number; }
export interface SkipContext { item: MediaItem; media: MediaItem["type"]; season: number; episode: number; voice: string; duration: number; }
export interface SkipProvider {
    getMarkers(context: SkipContext): Promise<SkipMarker[]>;
    saveMarkers(context: SkipContext, markers: SkipMarker[]): Promise<void>;
    resetMarkers(context: SkipContext): Promise<void>;
}
export type EnhancementMode = "off" | "light" | "high";
export interface VideoEnhancer {
    attach(video: HTMLVideoElement, mode: Exclude<EnhancementMode, "off">, onError: (reason: string) => void): Cleanup;
}

interface Runtime {
    plugin: InstalledPlugin;
    phase: Phase;
    style?: HTMLStyleElement;
    theme?: { tokens: Record<string, string>; fade: boolean };
    catalogs: Map<ProviderScope, CatalogProvider>;
    streams: Map<ProviderScope, StreamProvider>;
    library?: LibraryProvider;
    ai?: AiProvider;
    progress?: PlayerProgress;
    ratings?: RatingProvider;
    skips?: SkipProvider;
    enhancer?: VideoEnhancer;
    reaction?: unknown;
    subtitles?: unknown;
    nsfw?: unknown;
    settings?: SettingsRenderer;
    pages: Map<string, PluginPage>;
    layouts: Map<string, unknown>;
    features: Set<string>;
    intents: Map<string, IntentHandler>;
    messages: Set<PlayerMessageHandler>;
    cleanups: Set<Cleanup>;
}

export interface ProviderEntry<T> {
    key: string;
    pluginId: string;
    name: string;
    scope: ProviderScope;
    provider: T;
}

export interface PlayerPresence {
    title: string;
    episode: number;
    total: number;
    nsfw: boolean;
}
const playerPresence = writable<PlayerPresence | null>(null);
export function publishPlayerPresence(value: PlayerPresence | null) { playerPresence.set(value); }

const instances = new Map<string, Runtime>();
const activeRuntimes = writable<Runtime[]>([]);
export const embeddedPluginUrls = writable<Record<string, string>>({});
export const pluginErrors = writable<Record<string, string>>({});
export const pluginsLoading = writable(true);

const themePreferenceKey = "lumio:theme-plugin";
let preferredTheme = "";
let themeLoaded = false;
let appliedTheme: Runtime["theme"];
const themeTokens = new Set([
    "--bg-main", "--lumio-card", "--lumio-outline", "--accent", "--accent-hover",
    "--accent-soft", "--accent-border", "--accent-text", "--accent-hover-text", "--lumio-fade-background", "--lumio-fade-secondary", "--lumio-fade-first",
]);

function preferTheme(id: string) {
    preferredTheme = id;
    themeLoaded = true;
    try { localStorage.setItem(themePreferenceKey, id); } catch { /* Session selection still works. */ }
}

function applyRegisteredTheme() {
    if (!themeLoaded) {
        try { preferredTheme = localStorage.getItem(themePreferenceKey) || ""; } catch { /* Storage is optional. */ }
        themeLoaded = true;
    }
    const candidates = [...instances.values()].filter((runtime) => runtime.theme);
    const theme = (candidates.find((runtime) => runtime.plugin.id === preferredTheme) ?? candidates.at(-1))?.theme;
    if (theme === appliedTheme) return;
    appliedTheme = theme;
    const root = document.documentElement;
    for (const token of themeTokens) {
        const value = theme?.tokens[token === "--accent-hover-text" ? "--accent-text" : token];
        if (value) root.style.setProperty(token, value);
        else root.style.removeProperty(token);
    }
    root.classList.toggle("lumio-theme-fade", theme?.fade === true);
}

function publish() {
    applyRegisteredTheme();
    const merged = new Set<string>();
    if (instances.get("catalog")?.streams.has("anime")) merged.add("kodik-player");
    if (instances.get("series-catalog")?.streams.has("series")) merged.add("series-player");
    if (Number(instances.get("theme-ui")?.plugin.version.split(".")[0]) >= 3) merged.add("theme-ui-fade");
    activeRuntimes.set([...instances.values()].filter((runtime) => !merged.has(runtime.plugin.id))
        .sort((a, b) => a.plugin.id.localeCompare(b.plugin.id)));
}

function entry<T>(runtime: Runtime, scope: ProviderScope, provider: T): ProviderEntry<T> {
    const { id, name } = runtime.plugin;
    return { key: id + ":" + scope, pluginId: id, name, scope, provider };
}

export const catalogs = derived(activeRuntimes, (runtimes) =>
    runtimes.flatMap((runtime) => [...runtime.catalogs].map(([scope, provider]) => entry(runtime, scope, provider)))
);
export const streamProviders = derived(activeRuntimes, (runtimes) =>
    runtimes.flatMap((runtime) => [...runtime.streams].map(([scope, provider]) => entry(runtime, scope, provider)))
);
export const libraryProviders = derived(activeRuntimes, (runtimes) =>
    [{ key: "local-db:other", pluginId: "local-db", name: "Локальная библиотека", scope: "other" as const, provider: localLibrary as LibraryProvider },
        ...runtimes.flatMap((runtime) => runtime.library ? [entry(runtime, "other", runtime.library)] : [])]
);
export const selectedLibraryKey = writable("");
export const activeLibrary = derived([libraryProviders, selectedLibraryKey], ([entries, key]) =>
    entries.find((entry) => entry.key === key) ?? entries[0]
);
export const feedProviders = derived(activeRuntimes, (runtimes) =>
    runtimes.flatMap((runtime) => typeof runtime.ai?.generateFeed === "function"
        ? [entry(runtime, "other", runtime.ai)] : [])
);
export const ratingProviders = derived(activeRuntimes, (runtimes) => runtimes.flatMap((runtime) => runtime.ratings ? [entry(runtime, "other", runtime.ratings)] : []));
export const skipProviders = derived(activeRuntimes, (runtimes) => runtimes.flatMap((runtime) => runtime.skips ? [entry(runtime, "other", runtime.skips)] : []));
export const videoEnhancers = derived(activeRuntimes, (runtimes) => runtimes.flatMap((runtime) => runtime.enhancer ? [entry(runtime, "other", runtime.enhancer)] : []));
export const pluginPages = derived(activeRuntimes, (runtimes) => runtimes.flatMap((runtime) => [...runtime.pages.values()]));
export const pluginSettings = derived(activeRuntimes, (runtimes) => Object.fromEntries(
    runtimes.flatMap((runtime) => runtime.settings ? [[runtime.plugin.id, runtime.settings] as const] : [])
));

function report(id: string, error: unknown) {
    pluginErrors.update((errors) => ({ ...errors, [id]: errorText(error) }));
}

function clearError(id: string) {
    pluginErrors.update((errors) => {
        if (!Object.hasOwn(errors, id)) return errors;
        const copy = { ...errors };
        delete copy[id];
        return copy;
    });
}

function track(runtime: Runtime, callback: Cleanup): Cleanup {
    let pending = true;
    const cleanup = () => {
        if (!pending) return;
        pending = false;
        runtime.cleanups.delete(cleanup);
        callback();
    };
    runtime.cleanups.add(cleanup);
    return cleanup;
}

function dispose(runtime: Runtime) {
    runtime.phase = "disposed";
    for (const cleanup of [...runtime.cleanups].reverse()) {
        try {
            cleanup();
        } catch (error) {
            console.error("Ошибка завершения плагина", runtime.plugin.id, error);
        }
    }
    runtime.messages.clear();
    runtime.style?.remove();
    embeddedPluginUrls.update((urls) => { const next = { ...urls }; delete next[runtime.plugin.id]; return next; });
}

function deactivate(id: string) {
    if (id === "discord-rpc") void safeInvoke("discord_presence", { clientId: null, details: null }).catch(() => {});
    const runtime = instances.get(id);
    if (!runtime) return;
    instances.delete(id);
    dispose(runtime);
    publish();
}

function ensureAvailable(runtime: Runtime) {
    if (runtime.phase === "disposed") throw new Error("Плагин отключён: " + runtime.plugin.name);
}

export function isKodikPlugin(id?: string) { return id === "kodik-player" || id === "catalog"; }

function scopeFor(id: string): ProviderScope {
    if (isKodikPlugin(id)) return "anime";
    if (id === "series-catalog" || id === "series-player") return "series";
    return "other";
}

interface FetchOptions {
    method?: string;
    headers?: Record<string, string>;
    body?: unknown;
}

function createPluginApi(runtime: Runtime) {
    const id = runtime.plugin.id;
    function register(fn: () => void) {
        ensureAvailable(runtime);
        fn();
        if (runtime.phase === "active") publish();
    }
    function command<T = void>(name: string, args: Record<string, unknown>) {
        ensureAvailable(runtime);
        return safeInvoke<T>(name, args);
    }
    return {
        setTheme(tokens: Record<string, string>, fade = false, select = false) {
            register(() => {
                runtime.theme = { tokens, fade };
                if (select) preferTheme(id);
            });
        },
        enableFeature(feature: string) { register(() => runtime.features.add(feature)); },
        registerCatalogProvider(provider: CatalogProvider, scope = scopeFor(id)) {
            register(() => runtime.catalogs.set(scope, provider));
        },
        registerStreamProvider(provider: StreamProvider, scope = scopeFor(id)) {
            register(() => runtime.streams.set(scope, provider));
        },
        registerAiProvider(provider: AiProvider) { register(() => { runtime.ai = provider; }); },
        registerLibraryProvider(provider: LibraryProvider) { register(() => { runtime.library = provider; }); },
        registerRatingProvider(provider: RatingProvider) { register(() => { runtime.ratings = provider; }); },
        registerSkipProvider(provider: SkipProvider) { register(() => { runtime.skips = provider; }); },
        registerVideoEnhancer(provider: VideoEnhancer) {
            register(() => {
                runtime.enhancer = {
                    attach(video, mode, onError) {
                        ensureAvailable(runtime);
                        return track(runtime, provider.attach(video, mode, onError));
                    },
                };
            });
        },
        registerPlayerProgress(provider: PlayerProgress) { register(() => { runtime.progress = provider; }); },
        registerReactionProvider(provider: unknown) { register(() => { runtime.reaction = provider; }); },
        registerSubtitleProvider(provider: unknown) { register(() => { runtime.subtitles = provider; }); },
        registerNsfwCatalog(provider: unknown) { register(() => { runtime.nsfw = provider; }); },
        async fetch(url: string, options: FetchOptions = {}) {
            const body = typeof options.body === "string" ? options.body :
                options.body == null ? null : JSON.stringify(options.body);
            const text = await command<string>("plugin_fetch", {
                pluginId: id, url, method: options.method || "GET", headers: options.headers || null, body,
            });
            return { ok: true, status: 200, text: async () => text, json: async () => JSON.parse(text) };
        },
        cached<T>(key: string, ttl: number, load: () => Promise<T>) {
            ensureAvailable(runtime);
            if (!key || key.length > 512 || !Number.isFinite(ttl) || ttl < 0) throw new Error("Некорректный ключ кэша.");
            return cachedLoad("plugin:" + id + ":" + key, () => { ensureAvailable(runtime); return load(); }, Math.min(ttl, 7 * 86400000));
        },
        storage: {
            async get(pluginId: string, key: string) {
                ensureAvailable(runtime);
                if (pluginId !== id) {
                    throw new Error("Чужое хранилище недоступно.");
                }
                const raw = localStorage.getItem("plugin:" + pluginId + ":" + key);
                return raw ? JSON.parse(raw) : null;
            },
            async set(pluginId: string, key: string, value: unknown) {
                ensureAvailable(runtime);
                if (pluginId !== id) throw new Error("Чужое хранилище недоступно.");
                localStorage.setItem("plugin:" + pluginId + ":" + key, JSON.stringify(value));
            },
        },
        getLegacyThemePreferences() {
            ensureAvailable(runtime);
            if (id !== "theme-ui") throw new Error("Миграция темы недоступна.");
            const read = (key: string) => {
                try { const raw = localStorage.getItem(key); return raw ? JSON.parse(raw) : null; } catch { return null; }
            };
            return {
                preferred: localStorage.getItem(themePreferenceKey),
                static: read("plugin:theme-ui:theme-presets-v1"),
                fade: read("plugin:theme-ui-fade:theme-presets-v1"),
                oldAccent: read("plugin:theme-ui:theme-accent"),
                oldBackground: read("plugin:theme-ui:theme-bg"),
            };
        },
        subscribePlayerPresence(handler: (value: PlayerPresence | null) => void) {
            ensureAvailable(runtime);
            if (id !== "discord-rpc") throw new Error("Состояние плеера недоступно.");
            return track(runtime, playerPresence.subscribe(handler));
        },
        setDiscordPresence(clientId: string | null, details: string | null) {
            if (id !== "discord-rpc") throw new Error("Discord RPC недоступен.");
            return command("discord_presence", { clientId, details });
        },
        async getWatching() {
            ensureAvailable(runtime);
            if (id !== "release-tracker") throw new Error("Библиотека недоступна.");
            const records = await localLibrary.list() as LibraryRecord[];
            return records.filter((record) => record.status === "watching");
        },
        async getUpcoming(record: LibraryRecord) {
            ensureAvailable(runtime);
            if (id !== "release-tracker") throw new Error("Библиотека недоступна.");
            const type = record.type === "series" || String(record.id).startsWith("tmdb:tv:") ? "series" : "anime";
            const provider = get(catalogs).find((entry) => entry.scope === type)?.provider;
            if (type === "anime" && (record.type === "movie" || !/^\d+$/.test(String(record.shikimori_id || record.id)))) return {};
            if (!provider?.getUpcoming) throw new Error("Провайдер расписания недоступен.");
            return provider.getUpcoming(String(type === "anime" ? record.shikimori_id || record.id : record.id));
        },
        registerPluginPage(page: Omit<PluginPage, "pluginId">) {
            register(() => runtime.pages.set(page.id, {
                ...page,
                pluginId: id,
                action: page.action ? () => { ensureAvailable(runtime); return page.action?.(); } : undefined,
                render: page.render ? (mount) => {
                    ensureAvailable(runtime);
                    const cleanup = page.render?.(mount);
                    return cleanup ? track(runtime, cleanup) : undefined;
                } : undefined,
            }));
        },
        mountSettings(render: SettingsRenderer) {
            register(() => {
                runtime.settings = (mount) => {
                    ensureAvailable(runtime);
                    const cleanup = render(mount);
                    return cleanup ? track(runtime, cleanup) : undefined;
                };
            });
        },
        registerIntentHandler(role: string, handler: IntentHandler) {
            register(() => runtime.intents.set(role, handler));
        },
        dispatchIntent(role: string, payload: unknown) {
            ensureAvailable(runtime);
            return dispatchIntent(role, payload, id);
        },
        setLayoutConfig(pageId: string, config: unknown) {
            register(() => runtime.layouts.set(pageId, config));
        },
        async openUrl(url: string) {
            const approved = await command<string>("plugin_open_url", { pluginId: id, url });
            ensureAvailable(runtime);
            embeddedPluginUrls.update((urls) => ({ ...urls, [id]: approved }));
            const page = [...runtime.pages.values()].find((item) => item.action);
            if (page) window.location.hash = "#/plugin/" + encodeURIComponent(id) + "/" + encodeURIComponent(page.id);
        },
        onPlayerMessage(handler: PlayerMessageHandler): Cleanup {
            ensureAvailable(runtime);
            runtime.messages.add(handler);
            return () => { runtime.messages.delete(handler); };
        },
        onDispose(cleanup: Cleanup): Cleanup {
            ensureAvailable(runtime);
            return track(runtime, cleanup);
        },
        async fullscreen(on: boolean) {
            ensureAvailable(runtime);
            if (runtime.phase === "active") await setPlayerWindowFullscreen(on);
        },
    };
}

export async function dispatchIntent(role: string, payload: unknown, pluginId: string): Promise<boolean> {
    const replacement: Record<string, string> = { "kodik-player": "catalog", "series-player": "series-catalog", "theme-ui-fade": "theme-ui" };
    const handler = (instances.get(pluginId) ?? instances.get(replacement[pluginId]))?.intents.get(role);
    if (!handler) return false;
    await handler(payload);
    return true;
}

async function loadApprovedScript(index: string, api: ReturnType<typeof createPluginApi>) {
    // Rust approves the exact manifest, script and style before returning the entry.
    // The main realm is reserved for these first-party DOM plugins.
    const host = window as Window & {
        __lumioLoadApprovedPlugin?: (setup: (api: ReturnType<typeof createPluginApi>) => unknown) => void;
    };
    const blob = new Blob(["window.__lumioLoadApprovedPlugin(function (LumioAPI) {\n", index, "\n});"], {
        type: "text/javascript",
    });
    const url = URL.createObjectURL(blob);
    const script = document.createElement("script");
    script.src = url;
    let setup: Parameters<NonNullable<typeof host.__lumioLoadApprovedPlugin>>[0] | undefined;
    host.__lumioLoadApprovedPlugin = (callback) => { setup = callback; };
    try {
        await new Promise<void>((resolve, reject) => {
            script.onload = () => resolve();
            script.onerror = () => reject(new Error("Не удалось загрузить утверждённый скрипт плагина."));
            document.head.appendChild(script);
        });
    } finally {
        delete host.__lumioLoadApprovedPlugin;
        script.remove();
        URL.revokeObjectURL(url);
    }
    if (!setup) throw new Error("Скрипт плагина не зарегистрирован.");
    let timer: number | undefined;
    try {
        await Promise.race([
            Promise.resolve().then(() => setup!(api)),
            new Promise<never>((_, reject) => {
                timer = window.setTimeout(() => reject(new Error("Плагин не завершил запуск вовремя.")), 45000);
            }),
        ]);
    } finally { window.clearTimeout(timer); }
}

async function startPlugin(plugin: InstalledPlugin, selectTheme: boolean) {
    const runtime: Runtime = {
        plugin, phase: "activating", catalogs: new Map(), streams: new Map(), intents: new Map(),
        pages: new Map(), layouts: new Map(), features: new Set(),
        messages: new Set(), cleanups: new Set(),
    };
    try {
        const { index, style } = await safeInvoke<{ index: string | null; style: string | null }>(
            "plugin_read_entry", { pluginId: plugin.id },
        );
        if (!index) throw new Error("В архиве плагина отсутствует index.js.");
        await loadApprovedScript(index, createPluginApi(runtime));
        if (style) {
            runtime.style = document.createElement("style");
            runtime.style.dataset.pluginId = plugin.id;
            runtime.style.textContent = style;
            document.head.appendChild(runtime.style);
        }
        runtime.phase = "active";
        instances.set(plugin.id, runtime);
        if (selectTheme && runtime.theme) preferTheme(plugin.id);
        clearError(plugin.id);
        publish();
    } catch (error) {
        dispose(runtime);
        report(plugin.id, error);
        throw error;
    }
}

let pluginOperations: Promise<unknown> = Promise.resolve();
function runPluginOperation<T>(operation: () => Promise<T>): Promise<T> {
    const result = pluginOperations.then(operation);
    pluginOperations = result.catch(() => {});
    return result;
}

export function listPlugins() {
    return safeInvoke<InstalledPlugin[]>("list_plugins");
}

async function reconcileInstalled() {
    const plugins = await listPlugins();
    const enabled = new Set(plugins.filter((plugin) => plugin.enabled).map((plugin) => plugin.id));
    for (const id of instances.keys()) if (!enabled.has(id)) deactivate(id);
    return plugins;
}

async function startMissing(plugins: InstalledPlugin[], selectTheme = false) {
    const failures: string[] = [];
    for (const plugin of plugins) {
        if (!plugin.enabled || instances.has(plugin.id)) continue;
        try {
            await startPlugin(plugin, selectTheme);
        } catch (error) {
            failures.push(plugin.name + ": " + errorText(error));
        }
    }
    if (failures.length) throw new Error(failures.join("\n"));
}

export function activateEnabledPlugins() {
    return runPluginOperation(async () => {
        try {
            await startMissing(await reconcileInstalled());
        } finally {
            pluginsLoading.set(false);
        }
    });
}

export interface PluginCatalogEntry {
    id: string;
    name: string;
    version: string;
    description: string;
    category: string;
    sha256: string;
    url: string;
    contentSha256?: string;
    author?: string | null;
    sizeBytes?: number | null;
    longDescription?: string | null;
    allowedDomains?: string[] | null;
    capabilities?: string[] | null;
    storeCategory?: string | null;
    nsfw?: boolean | null;
}

export function loadPluginCatalog(source: string) {
    return safeInvoke<PluginCatalogEntry[]>("load_plugin_catalog", { source });
}

async function activateInstall(plugin: InstalledPlugin) {
    deactivate(plugin.id);
    try {
        await startMissing([plugin], true);
        await safeInvoke("confirm_plugin_install", { pluginId: plugin.id });
    } catch (reason) {
        deactivate(plugin.id);
        let previous: InstalledPlugin | null;
        try {
            previous = await safeInvoke<InstalledPlugin | null>("rollback_plugin_install", { pluginId: plugin.id });
            if (previous?.enabled) await startMissing([previous]);
            // Legacy halves may become effective again after rolling back a bundle.
            await startMissing(await reconcileInstalled());
        } catch (rollback) {
            throw new Error("Обновление не удалось. Восстановление требует внимания. " + errorText(reason) + " / " + errorText(rollback));
        }
        throw new Error("Установка отменена, прежнее состояние восстановлено. " + errorText(reason));
    }
    await reconcileInstalled();
    return plugin;
}

export function installCatalogPlugin(source: string, entry: PluginCatalogEntry) {
    return runPluginOperation(async () => {
        const plugin = await safeInvoke<InstalledPlugin>("install_catalog_plugin", { source, pluginId: entry.id, sha256: entry.sha256 });
        return activateInstall(plugin);
    });
}

export function installPlugg(path: string) {
    return runPluginOperation(async () => {
        const plugin = await safeInvoke<InstalledPlugin>("install_plugg", { path });
        return activateInstall(plugin);
    });
}

export function importPluginsFolder(path: string) {
    return runPluginOperation(async () => {
        const plugins = await safeInvoke<InstalledPlugin[]>("import_plugins_folder_command", { path });
        const failures: string[] = [];
        for (const plugin of plugins) {
            try { await activateInstall(plugin); }
            catch (error) { failures.push(plugin.name + ": " + errorText(error)); }
        }
        if (failures.length) throw new Error(failures.join("\n"));
        return plugins;
    });
}

export function togglePlugin(plugin: InstalledPlugin, enabled: boolean) {
    return runPluginOperation(async () => {
        await safeInvoke("toggle_plugin", { pluginId: plugin.id, enabled });
        if (enabled) await startMissing([{ ...plugin, enabled }], true);
        else {
            deactivate(plugin.id);
            clearError(plugin.id);
        }
    });
}

export function uninstallPlugg(pluginId: string) {
    return runPluginOperation(async () => {
        await safeInvoke("uninstall_plugg", { pluginId });
        deactivate(pluginId);
        clearError(pluginId);
        await startMissing(await reconcileInstalled());
    });
}

export function resolveStreams(provider: StreamProvider, request: PlaybackRequest) {
    return provider.getStreams(request.id, playbackMetadata(request), request);
}

function messageData(raw: unknown): Record<string, unknown> | null {
    if (typeof raw === "string") {
        try {
            raw = JSON.parse(raw);
        } catch {
            return null;
        }
    }
    return raw && typeof raw === "object" && !Array.isArray(raw) ? raw as Record<string, unknown> : null;
}

function iframeFullscreen(data: Record<string, unknown>): boolean | undefined {
    const event = data.key || data.event || data.type;
    if (event === "kodik_player_enter_fullscreen") return true;
    if (event === "kodik_player_exit_fullscreen") return false;
    if ((event === "fullscreen" || event === "fullscreenchange") && typeof data.fullscreen === "boolean") {
        return data.fullscreen;
    }
}

export type FramePlaybackEvent = { type: "play" | "pause" | "ended" } |
    { type: "time"; seconds: number; duration?: number } | { type: "duration"; seconds: number };

export function sendKodikCommand(frame: HTMLIFrameElement, method: "play" | "pause" | "seek", seconds?: number) {
    const url = httpsUrl(frame.src);
    if (!url || !frame.contentWindow) return;
    frame.contentWindow.postMessage({ key: "kodik_player_api", value: { method, seconds } }, new URL(url).origin);
}

function kodikPlaybackEvent(data: Record<string, unknown>): FramePlaybackEvent | undefined {
    const event = data.key || data.event || data.type;
    if (event === "kodik_player_play" || event === "kodik_player_video_started") return { type: "play" };
    if (event === "kodik_player_pause") return { type: "pause" };
    if (event === "kodik_player_video_ended") return { type: "ended" };
    const value = data.value && typeof data.value === "object" ? data.value as Record<string, unknown> : {};
    const duration = Number(value.duration ?? data.duration);
    const raw = typeof data.value === "number" || typeof data.value === "string" ? data.value : undefined;
    if (event === "kodik_player_duration_update" || event === "kodik_player_duration") {
        const seconds = Number(raw ?? duration);
        if (Number.isFinite(seconds) && seconds > 0) return { type: "duration", seconds };
    }
    const seconds = Number(raw ?? value.time ?? value.currentTime ?? value.seconds ?? data.timecode ?? data.seconds);
    if (!Number.isFinite(seconds) || seconds < 0) return;
    if (event === "kodik_player_time_update" || event === "kodik_player_time" || event === "kodik_player_seek") {
        return { type: "time", seconds, duration: Number.isFinite(duration) && duration > 0 ? duration : undefined };
    }
}

interface PlayerFrameBinding {
    pluginId: string;
    url: string;
    episode?: number;
    onEpisodeChange?: (episode: number) => void;
    onPlaybackEvent?: (event: FramePlaybackEvent) => void;
    onFullscreenChange?: (on: boolean, frame: HTMLIFrameElement) => void;
}

export function bindPlayerFrame(frame: HTMLIFrameElement, binding: PlayerFrameBinding) {
    function listen({ pluginId, url, episode, onEpisodeChange, onFullscreenChange, onPlaybackEvent }: PlayerFrameBinding): Cleanup {
        const runtime = instances.get(pluginId);
        const approved = httpsUrl(url);
        if (!runtime || !approved) return () => {};
        const origin = new URL(approved).origin;
        let fullscreen = false;
        let confirmedEpisode = false;
        let ended = false;
        const startedAt = performance.now();
        const handler = (event: MessageEvent) => {
            if (event.origin !== origin || !frame.contentWindow || event.source !== frame.contentWindow) return;
            const data = messageData(event.data);
            if (!data) return;
            const next = iframeFullscreen(data);
            if (next !== undefined) {
                fullscreen = next;
                onFullscreenChange?.(next, frame);
            }
            if (isKodikPlugin(pluginId)) {
                const playback = kodikPlaybackEvent(data);
                if (playback?.type === "ended") {
                    if (!ended) onPlaybackEvent?.(playback);
                    ended = true;
                } else if (playback) {
                    if (playback.type === "play") ended = false;
                    onPlaybackEvent?.(playback);
                }
                const event = data.key || data.event || data.type;
                const value = typeof data.value === "object" && data.value
                    ? (data.value as { episode?: unknown }).episode : data.value;
                const reported = Number(data.episode ?? value);
                if ((event === "episode" || event === "kodik_player_current_episode") &&
                    Number.isSafeInteger(reported) && reported > 0) {
                    if (reported === episode) confirmedEpisode = true;
                    // Ignore a default episode announced during iframe initialization.
                    else if (event === "episode" || confirmedEpisode ||
                        (document.activeElement === frame && performance.now() - startedAt > 1500)) {
                        onEpisodeChange?.(reported);
                    }
                }
            }
            for (const cb of runtime.messages) {
                try {
                    cb(data);
                } catch (error) {
                    report(pluginId, error);
                }
            }
        };
        window.addEventListener("message", handler);
        return track(runtime, () => {
            window.removeEventListener("message", handler);
            if (fullscreen) onFullscreenChange?.(false, frame);
        });
    }
    let cleanup = listen(binding);
    return {
        update(next: PlayerFrameBinding) {
            if (next.pluginId === binding.pluginId && next.url === binding.url &&
                next.episode === binding.episode && next.onEpisodeChange === binding.onEpisodeChange &&
                next.onFullscreenChange === binding.onFullscreenChange && next.onPlaybackEvent === binding.onPlaybackEvent) return;
            cleanup();
            binding = next;
            cleanup = listen(binding);
        },
        destroy() { cleanup(); },
    };
}

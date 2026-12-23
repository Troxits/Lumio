import { invoke } from "@tauri-apps/api/tauri";
import { writable, get } from "svelte/store";

// Ð’ Ð¾Ð±Ñ‹Ñ‡Ð½Ð¾Ð¼ Ð±Ñ€Ð°ÑƒÐ·ÐµÑ€Ðµ (dev Ñ‡ÐµÑ€ÐµÐ· Vite) Ð½ÐµÑ‚ window.__TAURI__.
// ÐÐµ Ð²Ñ‹Ð¿Ð¸Ð»Ð¸Ð²Ð°ÐµÐ¼ Tauri-Ð²Ñ‹Ð·Ð¾Ð²Ñ‹ â€” Ð´ÐµÐ»Ð°ÐµÐ¼ Ð°ÐºÐºÑƒÑ€Ð°Ñ‚Ð½Ñ‹Ð¹ Ð·Ð°Ð³Ð»ÑƒÑˆÐµÑ‡Ð½Ñ‹Ð¹ fallback,
// Ñ‡Ñ‚Ð¾Ð±Ñ‹ Ð¿Ñ€Ð¸Ð»Ð¾Ð¶ÐµÐ½Ð¸Ðµ Ð¾Ñ‚ÐºÑ€Ñ‹Ð²Ð°Ð»Ð¾ÑÑŒ Ð¸ Ð¿Ð¾ÐºÐ°Ð·Ñ‹Ð²Ð°Ð»Ð¾ ÑÐºÐµÐ»ÐµÑ‚, Ð° Ð¿Ð»Ð°Ð³Ð¸Ð½Ñ‹ Ð¿Ñ€Ð¾ÑÑ‚Ð¾ Ð½Ðµ Ð°ÐºÑ‚Ð¸Ð²Ð¸Ñ€Ð¾Ð²Ð°Ð»Ð¸ÑÑŒ.
const isTauri = typeof window !== "undefined" && typeof (window as any).__TAURI__ !== "undefined";

async function safeInvoke(cmd: string, args?: any) {
  if (!isTauri) {
    console.warn(`[Lumio dev] window.__TAURI__ Ð¾Ñ‚ÑÑƒÑ‚ÑÑ‚Ð²ÑƒÐµÑ‚ â€” invoke("${cmd}") Ð·Ð°Ð³Ð»ÑƒÑˆÑ‘Ð½`);
    if (cmd === "list_plugins") return [];
    if (cmd === "plugin_read_entry") return null;
    if (cmd === "plugin_fetch") return "";
    return null;
  }
  return invoke(cmd, args);
}

const intentHandlers = new Map<string, (payload: any) => void | Promise<void>>();
export const layoutConfigs = writable<Record<string, any>>({});

export interface ExternalPortal {
    id: string;
    title: string;
    badge: string;
    url: string;
    domainPattern: string;
    pageScript: string;
}

export const externalPortals = writable<ExternalPortal[]>([]);

export function registerIntentHandler(role: string, handler: (payload: any) => void | Promise<void>) {
    intentHandlers.set(role, handler);
}

export async function dispatchIntent(role: string, payload: any): Promise<boolean> {
    const handler = intentHandlers.get(role);
    if (!handler) {
        window.dispatchEvent(new CustomEvent("Lumio:missing-plugin", { detail: { role } }));
        return false;
    }
    await handler(payload);
    return true;
}

export interface CatalogProvider {
    getCatalog: (payload: any) => Promise<any[]>;
    getDetailsMeta: (id: string) => Promise<any>;
    refreshOngoings: () => Promise<any>;
}

export interface StreamProvider {
    getStreams: (id: string) => Promise<any[]>;
}

export interface NsfwCatalog {
    title: string;
    badge: string;
    getCatalog: (payload: any) => Promise<any[]>;
    getDetails: (id: string) => Promise<any>;
    openExternal: (url: string) => Promise<void>;
}

export interface LibraryProvider {
    list: () => Promise<any[]>;
    upsert: (fields: any) => Promise<any>;
    remove: (id: string) => Promise<void>;
    getFiltered: (filter: any) => Promise<any[]>;
}

export interface PlayerProgress {
    saveProgress: (id: string, positionSec: number, durationSec: number) => Promise<void>;
    loadProgress: (id: string) => Promise<{ positionSec: number; durationSec: number; ratio: number } | null>;
}

export interface ReactionProvider {
    react: (payload: any) => Promise<any>;
    getStore: () => Promise<any>;
}

export interface SubtitleProvider {
    getSubtitles: (id: string, lang?: string) => Promise<string | null>;
}

export const catalogProvider = writable<CatalogProvider | null>(null);
export const streamProvider = writable<StreamProvider | null>(null);
export const aiProvider = writable<any>(null);
export const nsfwCatalog = writable<NsfwCatalog | null>(null);
export const libraryProvider = writable<LibraryProvider | null>(null);
export const playerProgress = writable<PlayerProgress | null>(null);
export const reactionProvider = writable<ReactionProvider | null>(null);
export const subtitleProvider = writable<SubtitleProvider | null>(null);
export const features = writable<Record<string, boolean>>({});
export const enabledFeatures = features;

export const pluginSettings = writable<Record<string, (mount: HTMLElement) => (() => void) | void>>({});
export const pluginErrors = writable<Record<string, string>>({});

export interface PluginPage {
    id: string;
    pluginId: string;
    title: string;
    badge?: string;
    action: () => void | Promise<void>;
}

export const pluginPages = writable<Record<string, PluginPage[]>>({});
const activePluginIds = new Set<string>();

export function registerPluginPage(pluginId: string, page: Omit<PluginPage, "pluginId">) {
    pluginPages.update((groups) => ({
        ...groups,
        [pluginId]: [
            ...(groups[pluginId] || []).filter((item) => item.id !== page.id),
            { ...page, pluginId },
        ],
    }));
}

export async function activatePlugin(pluginId: string): Promise<void> {
    const entry = await safeInvoke<any>("plugin_read_entry", { pluginId });
    if (entry.style) {
        const styleId = `plugin-style-${pluginId}`;
        let style = document.getElementById(styleId) as HTMLStyleElement | null;
        if (!style) {
            style = document.createElement("style");
            style.id = styleId;
            document.head.appendChild(style);
        }
        style.textContent = entry.style;
    }
    if (!entry.index) throw new Error("index.js Ð¾Ñ‚ÑÑƒÑ‚ÑÑ‚Ð²ÑƒÐµÑ‚ Ð² Ð°Ñ€Ñ…Ð¸Ð²Ðµ Ð¿Ð»Ð°Ð³Ð¸Ð½Ð°");

    activePluginIds.add(pluginId);
    const pluginGlobal = LumioAPI as any;
    pluginGlobal.__activePluginId = pluginId;
    try {
        const executor = new Function("LumioAPI", entry.index);
        executor(pluginGlobal);
        pluginErrors.update((value) => ({ ...value, [pluginId]: "" }));
    } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        pluginErrors.update((value) => ({ ...value, [pluginId]: message }));
        throw error;
    }
}

export async function activateEnabledPlugins(): Promise<void> {
    catalogProvider.set(null);
    streamProvider.set(null);
    aiProvider.set(null);
    nsfwCatalog.set(null);
    libraryProvider.set(null);
    playerProgress.set(null);
    reactionProvider.set(null);
    subtitleProvider.set(null);
    externalPortals.set([]);
    intentHandlers.clear();
    layoutConfigs.set({});
    features.set({});
    pluginSettings.set({});
    pluginPages.set({});
    const plugins = await listPlugins();
    for (const plugin of plugins) {
        if (plugin.enabled) {
            try {
                await activatePlugin(plugin.id);
            } catch (_) {}
        }
    }
}

export async function installPlugg(path: string) {
    const result = await safeInvoke<any>("install_plugg", { path });
    if (result?.id) await activatePlugin(result.id);
    return result;
}

export async function listPlugins() {
    return safeInvoke<any[]>("list_plugins");
}

export async function togglePlugin(pluginId: string, enabled: boolean) {
    return safeInvoke("toggle_plugin", { pluginId, enabled });
}

export async function uninstallPlugg(pluginId: string) {
    return safeInvoke("uninstall_plugg", { pluginId });
}

export const LumioAPI = {
    enableFeature(feature: string) {
        features.update((value) => ({ ...value, [feature]: true }));
    },
    registerCatalogProvider(provider: CatalogProvider) {
        catalogProvider.set(provider);
    },
    registerStreamProvider(provider: StreamProvider) {
        streamProvider.set(provider);
    },
    registerAiProvider(provider: any) {
        aiProvider.set(provider);
    },
    registerLibraryProvider(provider: LibraryProvider) {
        libraryProvider.set(provider);
    },
    registerPlayerProgress(provider: PlayerProgress) {
        playerProgress.set(provider);
    },
    registerReactionProvider(provider: ReactionProvider) {
        reactionProvider.set(provider);
    },
    registerSubtitleProvider(provider: SubtitleProvider) {
        subtitleProvider.set(provider);
    },
    registerNsfwCatalog(provider: NsfwCatalog) {
        nsfwCatalog.set(provider);
    },
    registerWebviewHelper(domain: string, script: string) {
        const id = (LumioAPI as any).__activePluginId || "active";
        return safeInvoke("plugin_register_webview_helper", { pluginId: id, domain, script });
    },
    setHostRules(rules: string[]) {
        const id = (LumioAPI as any).__activePluginId || "active";
        return safeInvoke("plugin_set_host_rules", { pluginId: id, rules });
    },
    async fetch(url: string, options: any = {}) {
        const activeId = (LumioAPI as any).__activePluginId || "active";
        const pluginId = options.pluginId || activeId;
        const body =
            typeof options.body === "string"
                ? options.body
                : options.body
                  ? JSON.stringify(options.body)
                  : undefined;
        const text = await safeInvoke<string>("plugin_fetch", {
            pluginId,
            url,
            method: options.method || "GET",
            headers: options.headers || null,
            body: body || null,
        });
        return {
            ok: true,
            status: 200,
            text: async () => text,
            json: async () => JSON.parse(text),
        };
    },
    storage: {
        async get(pluginId: string, key: string) {
            const raw = localStorage.getItem(`plugin:${pluginId}:${key}`);
            return raw ? JSON.parse(raw) : null;
        },
        async set(pluginId: string, key: string, value: any) {
            localStorage.setItem(`plugin:${pluginId}:${key}`, JSON.stringify(value));
        },
    },
    registerPluginPage(page: Omit<PluginPage, "pluginId">) {
        const pluginId = (LumioAPI as any).__activePluginId || "active";
        registerPluginPage(pluginId, page);
    },
    mountSettings(renderFn: (mount: HTMLElement) => (() => void) | void) {
        const id = (LumioAPI as any).__activePluginId || "active";
        pluginSettings.update((value) => ({ ...value, [id]: renderFn }));
    },
    openWindow(winId: string, url: string, title: string) {
        return safeInvoke("plugin_open_window", { winId, url, title });
    },
    registerIntentHandler,
    dispatchIntent,
    setLayoutConfig(pageId: string, config: any) {
        layoutConfigs.update((value) => ({ ...value, [pageId]: config }));
    },
    registerExternalPortal(portal: ExternalPortal) {
        externalPortals.update((portals) => {
            const withoutDuplicate = portals.filter((item) => item.id !== portal.id);
            return [...withoutDuplicate, portal];
        });
        safeInvoke("plugin_register_webview_helper", {
            pluginId: portal.id,
            domain: portal.domainPattern,
            script: portal.pageScript,
        });
    },
    openUrl(url: string) {
        return safeInvoke("plugin_open_url", { url });
    },
    onPlayerMessage,
    fullscreen,
};

export function activeCatalog() {
    return get(catalogProvider);
}
export function activeStream() {
    return get(streamProvider);
}
export function activeAi() {
    return get(aiProvider);
}
export function activeLibrary() {
    return get(libraryProvider);
}
export function activeProgress() {
    return get(playerProgress);
}
export function activeReaction() {
    return get(reactionProvider);
}
export function activeSubtitles() {
    return get(subtitleProvider);
}

const playerMessageHandlers = new Set<(data: any) => void>();
let playerMessageListening = false;
export let playerMessageDevLog = false;
export function setPlayerMessageDevLog(enabled: boolean) {
    playerMessageDevLog = enabled;
}

function ensurePlayerMessageListening() {
    if (playerMessageListening) return;
    playerMessageListening = true;
    window.addEventListener("message", (e: MessageEvent) => {
        const raw = e.data;
        if (raw == null) return;
        let data: any = raw;
        if (typeof raw === "string") {
            const trimmed = raw.trim();
            if (!trimmed || trimmed === "[object Object]") return;
            if (trimmed.startsWith("{") || trimmed.startsWith("[")) {
                try {
                    data = JSON.parse(trimmed);
                } catch (_) {
                    return;
                }
            } else {
                return;
            }
        }
        if (typeof data !== "object") return;
        if (playerMessageDevLog) {
            try {
                console.debug("[player-message]", e.origin, data);
            } catch (_) {}
        }
        for (const cb of playerMessageHandlers) {
            try {
                cb(data);
            } catch (_) {}
        }
    });
}

export function onPlayerMessage(cb: (data: any) => void): () => void {
    ensurePlayerMessageListening();
    playerMessageHandlers.add(cb);
    return () => playerMessageHandlers.delete(cb);
}

export async function fullscreen(on: boolean) {
    try {
        const { appWindow } = await import("@tauri-apps/api/window");
        await appWindow.setFullscreen(on);
    } catch (_) {}
}


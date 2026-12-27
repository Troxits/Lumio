<script lang="ts">
    import { onDestroy, onMount } from "svelte";
    import { querystring } from "svelte-spa-router";
    import { preferredSource, readPlaybackPreferences, savePlaybackPreferences } from "../lib/playbackPreferences";
    import { cachedLoad } from "../lib/localCache";
    import { PlaybackSession, resumeRecord, playbackHistory, recordsForTitle } from "../lib/playbackHistory";
    import { rememberTitle } from "../lib/recentTitles";
    import RatingBadge from "../lib/RatingBadge.svelte";
    import SkipControls from "../lib/SkipControls.svelte";
    import MediaCard from "../lib/MediaCard.svelte";
    import TitleLibraryControls from "../lib/TitleLibraryControls.svelte";
    import { bindPlayerFrame, catalogs, pluginsLoading, resolveStreams, setPlayerWindowFullscreen, streamProviders,
        sendKodikCommand, isKodikPlugin, publishPlayerPresence, videoEnhancers, type EnhancementMode, type FramePlaybackEvent, type CatalogProvider, type ProviderEntry, type StreamProvider } from "../lib/pluginHost";
    import { episodeChoices, errorText, mediaTitle, mediaType, playbackSources, positiveInteger,
        providerScope, seasonChoices, watchPath, type MediaItem, type MediaType, type RelatedTitle, type StreamSource } from "../lib/media";

    export let params: { id: string; index: string };

    interface Target {
        id: string;
        media: MediaType;
        catalog: string | null;
        season: number;
        episode: number;
        resume: boolean;
    }

    let metadata: MediaItem | null = null;
    let media: MediaType = "other";
    let season = 1;
    let episode = 1;
    let selectedPlugin = "";
    let preferences = readPlaybackPreferences();
    let frame: HTMLIFrameElement;
    let directPlayer: { control(action: "toggle" | "back" | "forward" | "fullscreen"): Promise<void>; seek(seconds: number): void } | undefined;
    let episodeProgress: Record<number, { position: number; completed: boolean }> = {};
    let enhancement: EnhancementMode = "off";
    try {
        const saved = localStorage.getItem("lumio:enhancement");
        if (saved === "light" || saved === "high") enhancement = saved;
    } catch {}
    let enhancementError = "";
    $: if (source) enhancementError = "";
    function showEnhancementError(error: string) { enhancementError = error; }
    function chooseEnhancement(value: string) {
        enhancement = value === "light" || value === "high" ? value : "off";
        enhancementError = "";
        try { localStorage.setItem("lumio:enhancement", enhancement); } catch {}
    }
    function seek(seconds: number) {
        if (frame && kodikFrame) sendKodikCommand(frame, "seek", seconds);
        else if (source?.kind !== "embed") directPlayer?.seek(seconds);
    }
    function episodeTime(seconds: number) {
        return Math.floor(seconds / 60) + ":" + String(Math.floor(seconds % 60)).padStart(2, "0");
    }
    function updateEpisodeProgress() {
        if (!playbackSession) return;
        const previous = episodeProgress[episode];
        const next = { position: Math.floor(position), completed: playbackSession.isCompleted };
        if (previous?.position !== next.position || previous?.completed !== next.completed) episodeProgress = { ...episodeProgress, [episode]: next };
    }
    function toggleCurrentWatched() {
        if (!playbackSession) return;
        playbackSession.markCompleted(!playbackSession.isCompleted);
        updateEpisodeProgress();
    }
    let playing = false;
    let failedSources: string[] = [];
    let fallbackNotice = "";
    let playbackSession: PlaybackSession | undefined;
    let sessionKey = "";
    let progressKey = "";
    let historyRequest = 0;
    let historyReady = false;
    let resumeAt = 0;
    let frameResumed = false;
    let sourceTimer: number | undefined;
    let manualTracking = false;
    let manualTimer: number | undefined;
    let manualClock = 0;

    let position = 0;
    let duration = 0;
    let continuePlayback = false;
    let selectedSource = "";
    let streams: StreamSource[] = [];
    let related: RelatedTitle[] = [];
    let similar: MediaItem[] = [];
    let relatedRequest = 0;
    let relatedTarget = "";
    let relatedProvider: CatalogProvider | undefined;
    let metadataLoading = false;
    let streamsLoading = false;
    let detailError = "";
    let streamError = "";
    let playbackError = "";
    let playerSurface: HTMLElement;
    let windowFullscreen = false;
    let domFullscreen = false;
    let fullscreenTimer: number | undefined;
    let fallbackFrame: HTMLIFrameElement | undefined;
    let fullscreenRequest = 0;
    let disposed = false;
    let detailId = 0;
    let streamId = 0;
    let lastTarget = "";
    let lastCatalog: CatalogProvider | undefined;
    let lastPlayback: { provider?: StreamProvider; details: MediaItem | null; media: MediaType; season: number; episode: number } | undefined;

    function parseTarget(route: typeof params, query: string | undefined): Target {
        const options = new URLSearchParams(query);
        const value = options.get("media");
        const media = value === "anime" || value === "series" || value === "movie" || value === "other"
            ? value
            : mediaType({ id: route.id });
        return {
            id: route.id, media, catalog: options.get("catalog"),
            season: positiveInteger(options.get("season")), episode: positiveInteger(route.index), resume: options.get("resume") === "1",
        };
    }

    $: target = parseTarget(params, $querystring);
    $: catalogScope = target.id.startsWith("tmdb:") ? "series" : providerScope(target.media);
    $: catalog = $catalogs.find((entry) => entry.key === target.catalog) ??
        $catalogs.find((entry) => entry.scope === catalogScope);
    $: syncDetails(target, catalog, $pluginsLoading);
    $: syncRelated(target, catalog);
    $: visibleSimilar = similar.filter((item) => !related.some((relation) => String(relation.id) === String(item.id))).slice(0, 12);
    $: publishPlayerPresence(metadata ? { title: mediaTitle(metadata), episode: media === "movie" ? 0 : episode, total: episodes.length, nsfw: metadata.nsfw === true || ["rx", "r+", "hentai"].includes(String(metadata.rating || "").toLowerCase()) } : null);
    $: prefetch(target, $streamProviders);
    $: compatible = $streamProviders.filter((entry) => entry.scope === providerScope(media) || entry.scope === "other");
    $: player = compatible.find((entry) => entry.key === selectedPlugin) ?? compatible[0];
    $: syncStreams(player, metadata, media, season, episode);
    $: seasons = seasonChoices(metadata, streams);
    $: episodes = episodeChoices(metadata, streams, season, episode);
    $: sources = playbackSources(streams, season, episode).filter((item) =>
        item.kind !== "embed" || new URL(item.url).origin !== window.location.origin
    );
    $: source = preferredSource(sources.filter((item) => !failedSources.includes(item.id)), selectedSource, preferences.voice);
    $: syncHistory(metadata, media, season, episode, catalog?.key);
    $: syncSourceTracking(source ? source.id + ":" + source.url : "");
    $: kodikFrame = source?.kind === "embed" && isKodikPlugin(player?.pluginId);
    let trackingSource = "";
    function syncSourceTracking(key: string) {
        if (trackingSource === key) return;
        trackingSource = key;
        stopManualTracking();
        window.clearTimeout(sourceTimer);
    }

    function watchFrame(node: HTMLIFrameElement, id: string) {
        const loaded = () => window.clearTimeout(timer);
        const timer = window.setTimeout(() => {
            if (node.isConnected && source?.id === id) failSource("Не удалось загрузить iframe вовремя.");
        }, 20000);
        node.addEventListener("load", loaded, { once: true });
        return { destroy() { loaded(); node.removeEventListener("load", loaded); } };
    }


    function syncRelated(value: Target, entry: ProviderEntry<CatalogProvider> | undefined) {
        const provider = entry?.provider;
        const key = value.media + ":" + value.id;
        if (relatedTarget === key && relatedProvider === provider) return;
        relatedTarget = key;
        relatedProvider = provider;
        related = [];
        similar = [];
        const request = ++relatedRequest;
        const tmdbType = value.media === "movie" ? "movie" : value.media === "series" ? "tv" : undefined;
        if (provider?.getRelated) {
            void cachedLoad("related:" + entry?.key + ":" + key, () => provider.getRelated!(value.id, tmdbType)).then((items) => {
                if (request === relatedRequest) related = items;
            }).catch(() => {
                if (request === relatedRequest) related = [];
            });
        }
        if (provider?.getSimilar) {
            void cachedLoad("similar:" + entry?.key + ":" + key, () => provider.getSimilar!(value.id, tmdbType)).then((items) => {
                if (request === relatedRequest) similar = items;
            }).catch(() => {
                if (request === relatedRequest) similar = [];
            });
        }
    }

    function prefetch(value: Target, providers: ProviderEntry<StreamProvider>[]) {
        const entry = providers.find((item) => item.scope === providerScope(value.media));
        if (entry?.provider.prefetch) void entry.provider.prefetch(value.id).catch(() => {});
    }

    function syncDetails(value: Target, provider: ProviderEntry<CatalogProvider> | undefined, waiting: boolean) {
        if (waiting && !provider) {
            metadataLoading = true;
            return;
        }
        const key = JSON.stringify(value);
        if (key === lastTarget && provider?.provider === lastCatalog) return;
        if (key !== lastTarget) {
            selectedSource = "";
            continuePlayback = false;
        }
        lastTarget = key;
        lastCatalog = provider?.provider;
        void loadDetails(value, provider);
    }

    async function loadDetails(value: Target, provider: ProviderEntry<CatalogProvider> | undefined) {
        const id = ++detailId;
        metadata = null;
        detailError = "";
        failedSources = [];
        fallbackNotice = "";
        media = value.media;
        season = value.season;
        episode = value.episode;
        metadataLoading = Boolean(provider);

        const fallback: MediaItem = { id: value.id, type: value.media };
        try {
            const tmdbType = value.media === "movie" ? "movie" : value.media === "series" ? "tv" : undefined;
            const details = provider ? await cachedLoad("details:" + provider.key + ":" + value.id + ":" + (tmdbType || ""), () => provider.provider.getDetailsMeta(value.id, tmdbType), 30 * 60 * 1000) : fallback;
            if (id !== detailId) return;
            media = mediaType(details, value.media === "other" ? provider?.scope : value.media);
            season = details.seasons?.length && !details.seasons.some((item) => item.number === value.season)
                ? details.seasons[0].number : value.season;
            if (value.resume) {
                const previous = await resumeRecord({ ...details, type: media });
                if (id !== detailId) return;
                if (previous) {
                    season = previous.season;
                    episode = previous.episode;
                    if (previous.completed && media !== "movie") {
                        const count = details.seasons?.find((item) => item.number === season)?.episode_count ||
                            (typeof details.episodes === "number" ? details.episodes : 0);
                        if (count && episode < count) episode++;
                    }
                }
            }
            metadata = details;
            if (provider) rememberTitle({ ...details, type: media }, provider.key);
        } catch (reason) {
            if (id !== detailId) return;
            detailError = errorText(reason);
            if (value.media === "anime") {
                const previous = await resumeRecord(fallback);
                if (id !== detailId) return;
                if (value.resume && previous) { season = previous.season; episode = previous.episode; }
                metadata = previous?.item || fallback;
            }
        } finally {
            if (id === detailId) metadataLoading = false;
        }
    }

    function syncHistory(item: MediaItem | null, type: MediaType, seasonNumber: number, episodeNumber: number, catalogKey?: string) {
        const key = item ? JSON.stringify([item.id, type, seasonNumber, episodeNumber]) : "";
        if (key === sessionKey) return;
        sessionKey = key;
        const nextProgressKey = item ? JSON.stringify([item.id, type, seasonNumber]) : "";
        if (progressKey !== nextProgressKey) {
            episodeProgress = {};
            progressKey = nextProgressKey;
        }
        stopManualTracking();
        playbackSession?.close();
        playbackSession = undefined;
        historyReady = false;
        resumeAt = 0;
        const request = ++historyRequest;
        if (!item) return;
        void playbackHistory().then((history) => {
            const records = recordsForTitle(history, { ...item, type }).filter((record) => record.season === seasonNumber).sort((a, b) => a.updatedAt - b.updatedAt);
            const previous = records.filter((record) => record.episode === episodeNumber).at(-1);
            if (request !== historyRequest || disposed) return;
            episodeProgress = Object.fromEntries(records.map((record) => [record.episode, { position: record.position, completed: record.completed }]));
            playbackSession = new PlaybackSession(item, type, seasonNumber, episodeNumber, catalogKey, previous);
            resumeAt = playbackSession.resumeAt;
            position = resumeAt;
            duration = previous?.duration || 0;
            historyReady = true;
        });
    }

    function stopManualTracking() {
        window.clearInterval(manualTimer);
        manualTimer = undefined;
        manualTracking = false;
        playbackSession?.flush();
    }

    function toggleManualTracking() {
        if (manualTracking) { stopManualTracking(); return; }
        if (!playbackSession) return;
        manualTracking = true;
        manualClock = performance.now();
        manualTimer = window.setInterval(() => {
            const now = performance.now();
            const elapsed = (now - manualClock) / 1000;
            manualClock = now;
            if (document.visibilityState === "visible" && elapsed <= 2.5) playbackSession?.accountManual(elapsed);
        }, 1000);
    }

    function finishManualEpisode() {
        stopManualTracking();
        playbackSession?.ended();
        updateEpisodeProgress();
        if (preferences.autoNext) nextEpisode();
    }

    function trackTime(seconds: number) {
        if (!historyReady || !Number.isFinite(seconds)) return;
        if (!frameResumed && kodikFrame && frame && resumeAt > 0) {
            frameResumed = true;
            sendKodikCommand(frame, "seek", duration > 1 ? Math.min(resumeAt, duration - 1) : resumeAt);
            return;
        }
        position = seconds;
        playbackSession?.sample(seconds);
        updateEpisodeProgress();
    }

    function trackPlaying(value: boolean) {
        playing = value;
        playbackSession?.setPlaying(value);
        if (value) window.clearTimeout(sourceTimer);
    }

    function trackDuration(value: number) {
        if (!Number.isFinite(value)) return;
        duration = value;
        playbackSession?.setDuration(value);
    }

    function failSource(reason?: string) {
        window.clearTimeout(sourceTimer);
        if (!source || failedSources.includes(source.id)) return;
        stopManualTracking();
        playbackSession?.setPlaying(false);
        resumeAt = position;
        const previous = source;
        const next = sources.find((item) => item.id !== previous.id && !failedSources.includes(item.id));
        failedSources = [...failedSources, previous.id];
        if (next) {
            selectedSource = next.id;
            continuePlayback = true;
            fallbackNotice = "Источник " + previous.label + " недоступен. " + (reason ? reason + " " : "") + "Переключаем на " + next.label + ".";
        } else playbackError = "Источники не удалось воспроизвести. " + (reason ? reason + " " : "") + "Выберите другой плеер или повторите загрузку.";
    }

    function retrySources() {
        failedSources = [];
        selectedSource = "";
        fallbackNotice = playbackError = "";
        void loadStreams(player, metadata, media, season, episode, true);
    }

    function chooseEpisode(next: number) {
        if (episode === next) return;
        selectedSource = source?.id ?? selectedSource;
        continuePlayback = false;
        episode = next;
    }

    function chooseQuality(value: string) {
        if (value === "auto" || value === "max" || value === "economy") updatePreferences({ ...preferences, quality: value });
    }

    function updatePreferences(next: typeof preferences) {
        try {
            savePlaybackPreferences(next);
            if (preferences.voice !== next.voice) {
                selectedSource = "";
                continuePlayback = false;
            }
            preferences = next;
        } catch (reason) {
            playbackError = "Не удалось сохранить настройки. " + errorText(reason);
        }
    }

    function nextEpisode() {
        if (!source || !metadata || media === "movie" || streamsLoading) return;
        for (const candidate of episodes.filter((item) => item.number > episode)) {
            const available = playbackSources(streams, season, candidate.number);
            const same = available.find((item) => item.id === source.id || item.label === source.label);
            if (!same) continue;
            selectedSource = same.id;
            continuePlayback = true;
            episode = candidate.number;
            return;
        }
        for (const nextSeason of seasons.filter((item) => item.number > season)) {
            for (const candidate of episodeChoices(metadata, streams, nextSeason.number, 1)) {
                const same = playbackSources(streams, nextSeason.number, candidate.number)
                    .find((item) => item.label === source.label);
                if (!same) continue;
                selectedSource = same.id;
                continuePlayback = true;
                season = nextSeason.number;
                episode = candidate.number;
                return;
            }
        }
    }

    function onEnded() {
        playbackSession?.ended();
        updateEpisodeProgress();
        playing = false;
        if (preferences.autoNext) nextEpisode();
    }

    function onFramePlayback(event: FramePlaybackEvent) {
        if (event.type === "play") trackPlaying(true);
        else if (event.type === "pause") trackPlaying(false);
        else if (event.type === "ended") onEnded();
        else if (event.type === "time") {
            if (event.duration) trackDuration(event.duration);
            trackTime(event.seconds);
        }
        else if (event.type === "duration") trackDuration(event.seconds);
    }

    function onFrameLoad(event: Event) {
        if (event.currentTarget !== frame) return;
        stopManualTracking();
        trackPlaying(false);
        position = resumeAt;
        duration = 0;
        frameResumed = false;
        window.clearTimeout(sourceTimer);
        if (continuePlayback && kodikFrame) {
            sourceTimer = window.setTimeout(() => { if (!playing && continuePlayback) failSource(); }, 20000);
        }
        if (continuePlayback && kodikFrame && frame) sendKodikCommand(frame, "play");
    }

    function syncStreams(entry: ProviderEntry<StreamProvider> | undefined, details: MediaItem | null,
        type: MediaType, seasonNumber: number, episodeNumber: number) {
        const previous = lastPlayback;
        const provider = entry?.provider;
        if (previous && previous.provider === provider && previous.details === details && previous.media === type &&
            previous.season === seasonNumber && previous.episode === episodeNumber) return;
        if (!previous || previous.provider !== provider || previous.details !== details) streams = [];
        lastPlayback = { provider, details, media: type, season: seasonNumber, episode: episodeNumber };
        void loadStreams(entry, details, type, seasonNumber, episodeNumber);
    }

    async function loadStreams(
        entry: ProviderEntry<StreamProvider> | undefined,
        details: MediaItem | null,
        type: MediaType,
        seasonNumber: number,
        episodeNumber: number,
        forceRefresh = false,
    ) {
        const id = ++streamId;
        streamsLoading = Boolean(entry && details);
        streamError = playbackError = "";
        failedSources = [];
        fallbackNotice = "";
        if (!entry || !details) return;
        try {
            const results = await resolveStreams(entry.provider, {
                id: String(details.id), media: type, metadata: details, season: seasonNumber, episode: episodeNumber, forceRefresh,
            });
            if (id === streamId) {
                streams = results;
                const available = seasonChoices(details, results);
                if (available.length && !available.some((item) => item.number === seasonNumber)) {
                    season = available[0].number;
                }
            }
        } catch (reason) {
            if (id === streamId) streamError = errorText(reason);
        } finally {
            if (id === streamId) streamsLoading = false;
        }
    }

    function hasPlayerFullscreen() {
        return Boolean(document.fullscreenElement && playerSurface?.contains(document.fullscreenElement));
    }

    function changeWindowFullscreen(on: boolean) {
        if (windowFullscreen === on || (disposed && on)) return;
        windowFullscreen = on;
        const id = ++fullscreenRequest;
        void setPlayerWindowFullscreen(on).catch((error: unknown) => {
            if (disposed || id !== fullscreenRequest) return;
            windowFullscreen = !on;
            playbackError = "Не удалось изменить полноэкранный режим. " + errorText(error);
        });
    }

    function exitFullscreen() {
        window.clearTimeout(fullscreenTimer);
        changeWindowFullscreen(false);
        if (hasPlayerFullscreen()) void document.exitFullscreen().catch(() => {});
    }

    function handleDocumentFullscreen() {
        const active = hasPlayerFullscreen();
        if (active) {
            if (fallbackFrame === document.fullscreenElement && !windowFullscreen) {
                exitFullscreen();
                return;
            }
            window.clearTimeout(fullscreenTimer);
            changeWindowFullscreen(true);
        } else if (domFullscreen) {
            exitFullscreen();
        }
        domFullscreen = active;
    }

    function handleFrameFullscreen(on: boolean, frame: HTMLIFrameElement) {
        if (!on) {
            exitFullscreen();
            return;
        }
        changeWindowFullscreen(true);
        window.clearTimeout(fullscreenTimer);
        // Give the iframe's own Fullscreen API call priority. For a CSS-only
        // fullscreen button, use the outer iframe so the browser can handle Esc.
        if (document.fullscreenElement || !frame.requestFullscreen) return;
        fullscreenTimer = window.setTimeout(() => {
            if (disposed || !windowFullscreen || !frame.isConnected || document.fullscreenElement) return;
            fallbackFrame = frame;
            void frame.requestFullscreen().then(() => {
                if ((disposed || !windowFullscreen) && document.fullscreenElement === frame) {
                    return document.exitFullscreen();
                }
            }).catch(() => {}).finally(() => {
                if (fallbackFrame === frame) fallbackFrame = undefined;
            });
        }, 120);
    }

    function handleKeys(event: KeyboardEvent) {
        if (event.key === "Escape" && (windowFullscreen || hasPlayerFullscreen())) {
            exitFullscreen();
            return;
        }
        const target = event.target;
        if (event.defaultPrevented || event.ctrlKey || event.altKey || event.metaKey ||
            (target instanceof HTMLElement && (target.isContentEditable || target.closest("input, textarea, select, button, a")))) return;
        const key = event.key.toLowerCase();
        if (key === "n") {
            event.preventDefault();
            if (!event.repeat) nextEpisode();
            return;
        }
        if (!source || !player || streamsLoading) return;
        if (key === "f") {
            event.preventDefault();
            if (event.repeat) return;
            if (windowFullscreen || hasPlayerFullscreen()) exitFullscreen();
            else if (frame) {
                void frame.requestFullscreen().catch(() => handleFrameFullscreen(true, frame));
            } else if (directPlayer) void directPlayer.control("fullscreen").catch(() => {});
            return;
        }
        const action = key === " " ? "toggle" : key === "arrowleft" ? "back" : key === "arrowright" ? "forward" : undefined;
        if (!action || (action === "toggle" && event.repeat)) return;
        if (frame && kodikFrame) {
            event.preventDefault();
            if (action === "toggle") sendKodikCommand(frame, playing ? "pause" : "play");
            else sendKodikCommand(frame, "seek", Math.max(0, Math.min(duration || Number.MAX_SAFE_INTEGER, position + (action === "back" ? -10 : 10))));
        } else if (directPlayer) {
            event.preventDefault();
            void directPlayer.control(action).catch(() => {});
        }
    }

    function checkpoint() { playbackSession?.flush(); }

    onMount(() => {
        document.addEventListener("fullscreenchange", handleDocumentFullscreen);
        document.addEventListener("visibilitychange", checkpoint);
        window.addEventListener("pagehide", checkpoint);
        window.addEventListener("keydown", handleKeys, true);
        return () => {
            document.removeEventListener("fullscreenchange", handleDocumentFullscreen);
            document.removeEventListener("visibilitychange", checkpoint);
            window.removeEventListener("pagehide", checkpoint);
            window.removeEventListener("keydown", handleKeys, true);
        };
    });

    onDestroy(() => {
        disposed = true;
        exitFullscreen();
        detailId++;
        streamId++;
        relatedRequest++;
        historyRequest++;
        stopManualTracking();
        playbackSession?.close();
        window.clearTimeout(sourceTimer);
        publishPlayerPresence(null);
    });
</script>

<main class="mx-auto max-w-6xl space-y-5 p-4 sm:p-8" data-slot="plugin-slot" data-route-id={params.id}>
    <a class="text-sm text-accent hover:underline" href="#/">← В каталог</a>
    <h1 class="text-2xl font-bold" data-slot="info">{metadata ? mediaTitle(metadata) : "Плеер"}</h1>
    {#if detailError}
        <div role="alert" class="rounded-xl border border-red-800 bg-red-950/50 p-4 text-red-200">
            Не удалось загрузить сведения о тайтле. {detailError}
            <button type="button" class="ml-2 underline" on:click={() => loadDetails(target, catalog)}>Повторить</button>
        </div>
    {/if}

    {#if metadata}
        <RatingBadge item={{ ...metadata, type: media }} detailed />
        <TitleLibraryControls item={metadata} {media} />
    {/if}

    {#if metadata && player}
        <div class="flex flex-wrap gap-3" data-slot="episodes">
            {#if compatible.length > 1}
                <label class="grid gap-1 text-sm">
                    Плеер
                    <select class="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2" value={player.key}
                        on:change={(event) => {
                            selectedPlugin = event.currentTarget.value;
                            selectedSource = "";
                            continuePlayback = false;
                        }}>
                        {#each compatible as item (item.key)}<option value={item.key}>{item.name}</option>{/each}
                    </select>
                </label>
            {/if}
            {#if media !== "movie"}
                {#if seasons.length > 1}
                    <label class="grid gap-1 text-sm">
                        Сезон
                        <select class="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2" value={season}
                            on:change={(event) => {
                                season = Number(event.currentTarget.value);
                                episode = 1;
                                continuePlayback = false;
                            }}>
                            {#each seasons as item (item.number)}
                                <option value={item.number}>{item.title || "Сезон " + item.number}</option>
                            {/each}
                        </select>
                    </label>
                {/if}
            {/if}
            {#if sources.length > 1}
                <label class="grid gap-1 text-sm">
                    Источник или озвучка
                    <select class="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2" value={source?.id}
                        on:change={(event) => {
                            selectedSource = event.currentTarget.value;
                            failedSources = failedSources.filter((id) => id !== selectedSource);
                            resumeAt = position;
                            continuePlayback = false;
                            playbackError = "";
                        }}>
                        {#each sources as item (item.id)}<option value={item.id}>{item.label}</option>{/each}
                    </select>
                </label>
            {/if}
        </div>
    {/if}

    {#if metadata && player && media !== "movie" && episodes.length}
        <section class="space-y-2" aria-label="Серии">
            <div class="flex flex-wrap items-center justify-between gap-2">
                <h2 class="text-sm font-semibold">Серии</h2>
                <button type="button" class="rounded-lg border border-zinc-700 px-3 py-1.5 text-xs hover:border-accent" disabled={!historyReady}
                    on:click={toggleCurrentWatched}>{episodeProgress[episode]?.completed ? "Снять отметку просмотра" : "Отметить просмотренной"}</button>
            </div>
            <div class="episode-grid">
                {#each episodes as item (item.number)}
                    {@const progress = episodeProgress[item.number]}
                    <button type="button" aria-pressed={episode === item.number} aria-label={"Серия " + item.number + (progress?.completed ? ", просмотрена" : progress?.position ? ", " + episodeTime(progress.position) : "")}
                        title={item.title || "Серия " + item.number} class="min-h-[56px] rounded-lg border px-1 py-2 text-sm font-semibold transition-colors hover:border-accent"
                        class:episode-watched={progress?.completed} class:episode-selected={episode === item.number}
                        class:episode-neutral={!progress?.completed} on:click={() => chooseEpisode(item.number)}>
                        <span class="block">{item.number}</span>
                        {#if progress?.completed}<span class="block text-xs">✓</span>
                        {:else if progress?.position > 0}<span class="block text-xs font-normal text-zinc-400">{episodeTime(progress.position)}</span>{/if}
                    </button>
                {/each}
            </div>
        </section>
    {/if}

    {#if resumeAt > 0}
        <p class="text-sm text-zinc-400">Продолжение с {Math.floor(resumeAt / 60)}:{String(Math.floor(resumeAt % 60)).padStart(2, "0")}</p>
    {/if}
    <details class="rounded-xl border lumio-surface-card p-3">
        <summary class="cursor-pointer text-sm font-semibold">Настройки воспроизведения</summary>
        <div class="mt-3 flex flex-wrap items-end gap-3">
            <label class="grid gap-1 text-sm">
                Предпочитаемая озвучка
                <select class="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2" value={preferences.voice}
                    on:change={(event) => updatePreferences({ ...preferences, voice: event.currentTarget.value })}>
                    <option value="">По умолчанию</option>
                    {#each [...new Set([preferences.voice, ...sources.filter((item) => item.label.startsWith("Озвучка · ")).map((item) => item.label)])].filter(Boolean) as voice}
                        <option value={voice}>{voice.replace("Озвучка · ", "")}</option>
                    {/each}
                </select>
            </label>
            <label class="grid gap-1 text-sm">
                Качество HLS
                <select class="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2" value={preferences.quality}
                    on:change={(event) => chooseQuality(event.currentTarget.value)}>
                    <option value="max">Максимум</option><option value="auto">Авто</option><option value="economy">Экономия</option>
                </select>
            </label>
            <label class="flex items-center gap-2 text-sm">
                <input type="checkbox" checked={preferences.autoNext}
                    on:change={(event) => updatePreferences({ ...preferences, autoNext: event.currentTarget.checked })} />
                Автопереход на следующую серию
            </label>
        </div>
        <p class="mt-2 text-xs text-zinc-400">Space — пауза / пуск · F — полный экран · ← / → — 10 сек · N — следующая серия</p>
    </details>

    {#if $videoEnhancers.length && source}
        <div class="flex flex-wrap items-center gap-2 text-sm">
            <label for="video-enhancement">Апскейлер</label>
            <select id="video-enhancement" class="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2" value={enhancement}
                disabled={source.kind === "embed"} on:change={(event) => chooseEnhancement(event.currentTarget.value)}>
                <option value="off">Выкл</option><option value="light">Лёгкий</option><option value="high">Высокий</option>
            </select>
            {#if source.kind === "embed"}<span class="text-xs text-zinc-400">Недоступен внутри внешнего iframe.</span>{/if}
            {#if enhancementError}<span role="status" class="text-xs text-zinc-400">{enhancementError}</span>{/if}
        </div>
    {/if}
    <section class="overflow-hidden rounded-xl border border-zinc-800 bg-zinc-950"
        data-slot="player-overlay" bind:this={playerSurface} aria-busy={metadataLoading || streamsLoading}>
        {#if metadataLoading || streamsLoading || $pluginsLoading || (metadata && !historyReady)}
            <div class="grid aspect-video place-items-center p-6 text-zinc-400" role="status">Загружаем источники…</div>
        {:else if metadata && !player}
            <p class="p-6 text-zinc-400">
                Активируйте подходящий плеер в <a class="text-accent underline" href="#/plugins">плагинах</a>.
            </p>
        {:else if streamError}
            <div role="alert" class="space-y-2 p-6 text-red-200">
                <p>Не удалось загрузить источники. {streamError}</p>
                <button type="button" class="underline" on:click={retrySources}>Повторить</button>
            </div>
        {:else if source && player && metadata}
            {#key player.key + "/" + season + "/" + episode + "/" + source.url}
                {#if source.kind === "embed"}
                    <iframe bind:this={frame} on:load={onFrameLoad} on:error={() => failSource()} use:watchFrame={source.id} class="aspect-video w-full border-0" title={mediaTitle(metadata) + " · " + source.label}
                        src={source.url} use:bindPlayerFrame={{
                            pluginId: player.pluginId, url: source.url, episode,
                            onEpisodeChange: chooseEpisode, onFullscreenChange: handleFrameFullscreen, onPlaybackEvent: onFramePlayback,
                        }}
                        allow="fullscreen; autoplay; picture-in-picture" allowfullscreen
                        sandbox="allow-scripts allow-same-origin allow-presentation"></iframe>
                {:else}
                    {#await import("../lib/StreamVideo.svelte")}
                        <div class="grid aspect-video place-items-center p-6 text-zinc-400" role="status">Загружаем плеер…</div>
                    {:then component}
                        <svelte:component this={component.default} bind:this={directPlayer} url={source.url} hls={source.kind === "hls"} autoplay={continuePlayback} {onEnded} {resumeAt} quality={preferences.quality}
                            onTime={trackTime} onDuration={trackDuration} onPlaying={trackPlaying}
                            enhancer={$videoEnhancers[0]?.provider} {enhancement} onEnhancementError={showEnhancementError}
                            onQualityFallback={() => (fallbackNotice = "Плеер переключился на авто-качество из-за буферизации.")}
                            title={mediaTitle(metadata)} onError={() => failSource()} />
                    {:catch reason}
                        <p role="alert" class="p-6 text-red-200">Не удалось открыть плеер. {errorText(reason)}</p>
                    {/await}
                {/if}
            {/key}
        {:else}
            <p class="p-6 text-zinc-400">Для этого тайтла нет доступного источника.</p>
        {/if}
        {#if metadata && source && historyReady && !streamsLoading && (source.kind !== "embed" || kodikFrame)}
            <SkipControls context={{ item: metadata, media, season, episode, voice: source.label, duration }} {position} {playing} {seek} />
        {/if}
    </section>
    {#if source?.kind === "embed" && !kodikFrame && !streamsLoading}
        <div class="flex flex-wrap items-center gap-2 text-sm text-zinc-400">
            <span>Этот источник не передаёт позицию. Учёт времени вручную:</span>
            <button type="button" class="rounded-lg border border-zinc-700 px-3 py-1.5" on:click={toggleManualTracking}>{manualTracking ? "Пауза учёта" : "Начать учёт"}</button>
            <button type="button" class="rounded-lg border border-zinc-700 px-3 py-1.5" on:click={finishManualEpisode}>{media === "movie" ? "Фильм просмотрен" : "Серия просмотрена"}</button>
        </div>
    {/if}
    {#if source?.kind === "embed" && sources.length > 1}<button type="button" class="text-sm text-accent hover:underline" on:click={() => failSource()}>Источник не работает · переключить</button>{/if}
    {#if fallbackNotice}<p role="status" class="text-zinc-400 text-sm">{fallbackNotice}</p>{/if}
    {#if playbackError}<p role="alert" class="text-red-200">{playbackError} <button type="button" class="underline" on:click={retrySources}>Повторить</button></p>{/if}
    {#if metadata?.description}<p class="whitespace-pre-line text-sm text-zinc-400">{metadata.description.replace(/<[^>]*>/g, "")}</p>{/if}
    {#if related.length}
        <section class="space-y-4" aria-label={media === "anime" ? "Связанные аниме" : "Связанные тайтлы"}>
            <h2 class="text-sm font-semibold">{media === "anime" ? "Связанные аниме" : "Связанные тайтлы"}</h2>
            <div class={media === "anime" ? "grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-6" : "flex gap-3 overflow-x-auto pb-2"}>
                {#each (media === "anime" ? related : related.slice(0, 12)) as item (String(item.id))}
                    <div class={media === "anime" ? "min-w-0" : "w-36 shrink-0 sm:w-40"}>
                        <MediaCard {item} href={watchPath(item, media, catalog?.key)} note={item.relation || ""} />
                    </div>
                {/each}
            </div>
        </section>
    {/if}
    {#if visibleSimilar.length}
        <section class="space-y-4" aria-label="Похожие">
            <h2 class="text-sm font-semibold">Похожие</h2>
            <div class="flex gap-3 overflow-x-auto pb-2">
                {#each visibleSimilar as item (String(item.id))}
                    <div class="w-36 shrink-0 sm:w-40">
                        <MediaCard {item} href={watchPath(item, media, catalog?.key)} />
                    </div>
                {/each}
            </div>
        </section>
    {/if}
</main>

<style>
    .episode-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(72px, 1fr)); gap: .5rem; }
    @media (min-width: 1024px) { .episode-grid { grid-template-columns: repeat(12, minmax(0, 1fr)); } }
    .episode-neutral { background: var(--lumio-card); border-color: var(--lumio-outline); }
    .episode-watched { background: #14532d; color: #dcfce7; border-color: #22c55e; }
    .episode-selected { outline: 2px solid var(--accent); outline-offset: 1px; }
</style>

<script lang="ts">
    import { onDestroy, onMount } from "svelte";
    import { querystring } from "svelte-spa-router";
    import { preferredSource, readPlaybackPreferences, savePlaybackPreferences } from "../lib/playbackPreferences";
    import { rememberTitle } from "../lib/recentTitles";
    import MediaCard from "../lib/MediaCard.svelte";
    import TitleLibraryControls from "../lib/TitleLibraryControls.svelte";
    import { bindPlayerFrame, catalogs, pluginsLoading, resolveStreams, setPlayerWindowFullscreen, streamProviders,
        sendKodikCommand, publishPlayerPresence, type FramePlaybackEvent, type CatalogProvider, type ProviderEntry, type StreamProvider } from "../lib/pluginHost";
    import { episodeChoices, errorText, mediaTitle, mediaType, playbackSources, positiveInteger,
        providerScope, seasonChoices, watchPath, type MediaItem, type MediaType, type RelatedTitle, type StreamSource } from "../lib/media";

    export let params: { id: string; index: string };

    interface Target {
        id: string;
        media: MediaType;
        catalog: string | null;
        season: number;
        episode: number;
    }

    let metadata: MediaItem | null = null;
    let media: MediaType = "other";
    let season = 1;
    let episode = 1;
    let selectedPlugin = "";
    let preferences = readPlaybackPreferences();
    let frame: HTMLIFrameElement;
    let directPlayer: { control(action: "toggle" | "back" | "forward" | "fullscreen"): Promise<void> } | undefined;
    let playing = false;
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
            season: positiveInteger(options.get("season")), episode: positiveInteger(route.index),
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
    $: source = preferredSource(sources, selectedSource, preferences.voice);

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
            void provider.getRelated(value.id, tmdbType).then((items) => {
                if (request === relatedRequest) related = items;
            }).catch(() => {
                if (request === relatedRequest) related = [];
            });
        }
        if (provider?.getSimilar) {
            void provider.getSimilar(value.id, tmdbType).then((items) => {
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
        media = value.media;
        season = value.season;
        episode = value.episode;
        metadataLoading = Boolean(provider);

        const fallback: MediaItem = { id: value.id, type: value.media };
        try {
            const tmdbType = value.media === "movie" ? "movie" : value.media === "series" ? "tv" : undefined;
            const details = provider ? await provider.provider.getDetailsMeta(value.id, tmdbType) : fallback;
            if (id !== detailId) return;
            media = mediaType(details, value.media === "other" ? provider?.scope : value.media);
            season = details.seasons?.length && !details.seasons.some((item) => item.number === value.season)
                ? details.seasons[0].number : value.season;
            metadata = details;
            if (provider) rememberTitle({ ...details, type: media }, provider.key);
        } catch (reason) {
            if (id !== detailId) return;
            detailError = errorText(reason);
            if (value.media === "anime") metadata = fallback;
        } finally {
            if (id === detailId) metadataLoading = false;
        }
    }

    function chooseEpisode(next: number) {
        if (episode === next) return;
        selectedSource = source?.id ?? selectedSource;
        continuePlayback = false;
        episode = next;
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
        playing = false;
        if (preferences.autoNext) nextEpisode();
    }

    function onFramePlayback(event: FramePlaybackEvent) {
        if (event.type === "play") playing = true;
        else if (event.type === "pause") playing = false;
        else if (event.type === "ended") onEnded();
        else if (event.type === "time") position = event.seconds;
        else if (event.type === "duration") duration = event.seconds;
    }

    function onFrameLoad(event: Event) {
        if (event.currentTarget !== frame) return;
        playing = false;
        position = duration = 0;
        if (continuePlayback && player?.pluginId === "kodik-player" && frame) sendKodikCommand(frame, "play");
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
    ) {
        const id = ++streamId;
        streamsLoading = Boolean(entry && details);
        streamError = playbackError = "";
        if (!entry || !details) return;
        try {
            const results = await resolveStreams(entry.provider, {
                id: String(details.id), media: type, metadata: details, season: seasonNumber, episode: episodeNumber,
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
        if (frame && player.pluginId === "kodik-player") {
            event.preventDefault();
            if (action === "toggle") sendKodikCommand(frame, playing ? "pause" : "play");
            else sendKodikCommand(frame, "seek", Math.max(0, Math.min(duration || Number.MAX_SAFE_INTEGER, position + (action === "back" ? -10 : 10))));
        } else if (directPlayer) {
            event.preventDefault();
            void directPlayer.control(action).catch(() => {});
        }
    }

    onMount(() => {
        document.addEventListener("fullscreenchange", handleDocumentFullscreen);
        window.addEventListener("keydown", handleKeys, true);
        return () => {
            document.removeEventListener("fullscreenchange", handleDocumentFullscreen);
            window.removeEventListener("keydown", handleKeys, true);
        };
    });

    onDestroy(() => {
        disposed = true;
        exitFullscreen();
        detailId++;
        streamId++;
        relatedRequest++;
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
                <label class="grid gap-1 text-sm">
                    Эпизод
                    <select class="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2" value={episode}
                        on:change={(event) => chooseEpisode(Number(event.currentTarget.value))}>
                        {#each episodes as item (item.number)}
                            <option value={item.number}>{item.title || "Серия " + item.number}</option>
                        {/each}
                    </select>
                </label>
            {/if}
            {#if sources.length > 1}
                <label class="grid gap-1 text-sm">
                    Источник или озвучка
                    <select class="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2" value={source?.id}
                        on:change={(event) => {
                            selectedSource = event.currentTarget.value;
                            continuePlayback = false;
                            playbackError = "";
                        }}>
                        {#each sources as item (item.id)}<option value={item.id}>{item.label}</option>{/each}
                    </select>
                </label>
            {/if}
        </div>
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
            <label class="flex items-center gap-2 text-sm">
                <input type="checkbox" checked={preferences.autoNext}
                    on:change={(event) => updatePreferences({ ...preferences, autoNext: event.currentTarget.checked })} />
                Автопереход на следующую серию
            </label>
        </div>
        <p class="mt-2 text-xs text-zinc-400">Space — пауза / пуск · F — полный экран · ← / → — 10 сек · N — следующая серия</p>
    </details>

    <section class="overflow-hidden rounded-xl border border-zinc-800 bg-zinc-950"
        data-slot="player-overlay" bind:this={playerSurface} aria-busy={metadataLoading || streamsLoading}>
        {#if metadataLoading || streamsLoading || $pluginsLoading}
            <div class="grid aspect-video place-items-center p-6 text-zinc-400" role="status">Загружаем источники…</div>
        {:else if metadata && !player}
            <p class="p-6 text-zinc-400">
                Активируйте подходящий плеер в <a class="text-accent underline" href="#/plugins">плагинах</a>.
            </p>
        {:else if streamError}
            <div role="alert" class="space-y-2 p-6 text-red-200">
                <p>Не удалось загрузить источники. {streamError}</p>
                <button type="button" class="underline" on:click={() => loadStreams(player, metadata, media, season, episode)}>Повторить</button>
            </div>
        {:else if source && player && metadata}
            {#key player.key + "/" + season + "/" + episode + "/" + source.url}
                {#if source.kind === "embed"}
                    <iframe bind:this={frame} on:load={onFrameLoad} class="aspect-video w-full border-0" title={mediaTitle(metadata) + " · " + source.label}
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
                        <svelte:component this={component.default} bind:this={directPlayer} url={source.url} hls={source.kind === "hls"} autoplay={continuePlayback} {onEnded}
                            title={mediaTitle(metadata)} onError={() => (playbackError = "Видео не удалось воспроизвести. Выберите другой источник.")} />
                    {:catch reason}
                        <p role="alert" class="p-6 text-red-200">Не удалось открыть плеер. {errorText(reason)}</p>
                    {/await}
                {/if}
            {/key}
        {:else}
            <p class="p-6 text-zinc-400">Для этого тайтла нет доступного источника.</p>
        {/if}
    </section>
    {#if playbackError}<p role="alert" class="text-red-200">{playbackError}</p>{/if}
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

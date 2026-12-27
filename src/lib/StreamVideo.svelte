<script lang="ts">
    import { onDestroy } from "svelte";
    import type { EnhancementMode, VideoEnhancer } from "./pluginHost";
    import type HlsEngine from "hls.js";
    import { Player, Video, Hls, DefaultUi } from "@vime/svelte";
    import "@vime/core/themes/default.css";
    import hlsLibraryUrl from "hls.js/dist/hls.min.js?url";

    export let url: string;
    export let hls: boolean;
    export let title: string;
    export let onError: () => void;
    export let onEnded: () => void;
    export let autoplay = false;
    export let resumeAt = 0;
    export let quality: "auto" | "max" | "economy" = "max";
    export let onTime: (seconds: number) => void = () => {};
    export let onDuration: (seconds: number) => void = () => {};
    export let onPlaying: (playing: boolean) => void = () => {};
    export let onQualityFallback: () => void = () => {};
    export let enhancer: VideoEnhancer | undefined = undefined;
    export let enhancement: EnhancementMode = "off";
    export let onEnhancementError: (reason: string) => void = () => {};
    let videoProvider: InstanceType<typeof Video>;
    let mediaElement: HTMLVideoElement | undefined;
    let listeningElement: HTMLElement | undefined;
    function handleMedia(event: Event) {
        const video = (event as CustomEvent).detail;
        if (video instanceof HTMLVideoElement) mediaElement = video;
        else if (video === undefined) mediaElement = undefined;
    }
    function listenMedia(element: HTMLElement | undefined) {
        if (listeningElement === element) return;
        listeningElement?.removeEventListener("vmMediaElChange", handleMedia);
        listeningElement = element;
        listeningElement?.addEventListener("vmMediaElChange", handleMedia);
    }
    let enhancementCleanup: (() => void) | undefined;

    function stopEnhancement() {
        try { enhancementCleanup?.(); } catch { /* The original video always remains available. */ }
        enhancementCleanup = undefined;
    }

    function syncEnhancement(video: HTMLVideoElement | undefined, renderer: VideoEnhancer | undefined, mode: EnhancementMode) {
        stopEnhancement();
        if (!video || !renderer || mode === "off" || disposed) return;
        try {
            enhancementCleanup = renderer.attach(video, mode, (reason) => {
                onEnhancementError(reason);
                stopEnhancement();
            });
        } catch { onEnhancementError("Апскейлер недоступен. Используется обычное видео."); }
    }
    $: syncEnhancement(mediaElement, enhancer, enhancement);

    async function resolveMediaElement() {
        try {
            const adapter = await (hls ? provider : videoProvider)?.getAdapter();
            const internal = await adapter?.getInternalPlayer();
            const video = internal instanceof HTMLVideoElement ? internal : internal?.media;
            if (!disposed && video instanceof HTMLVideoElement) mediaElement = video;
        } catch { /* The event listener can still supply the native element. */ }
    }

    export function seek(seconds: number) {
        const element = player?.ref();
        if (element && Number.isFinite(seconds)) element.currentTime = Math.max(0, Math.min(element.duration || seconds, seconds));
    }

    let bufferTimer: number | undefined;
    let retried = false;
    let lastErrorAt = -1000;
    let resumed = false;
    let engineRef: HlsEngine | undefined;
    let appliedQuality = "";

    let player: InstanceType<typeof Player>;
    $: listenMedia(player?.ref());

    export async function control(action: "toggle" | "back" | "forward" | "fullscreen") {
        const element = player?.ref();
        if (!element) return;
        if (action === "toggle") {
            if (element.paused) await player.play();
            else await player.pause();
        } else if (action === "fullscreen") {
            if (element.isFullscreenActive) await player.exitFullscreen();
            else await player.enterFullscreen();
        } else {
            const next = element.currentTime + (action === "back" ? -10 : 10);
            element.currentTime = Math.max(0, Math.min(element.duration > 0 ? element.duration : Number.MAX_SAFE_INTEGER, next));
        }
    }
    let provider: InstanceType<typeof Hls>;
    $: if (engineRef && quality !== appliedQuality) applyQuality(engineRef, quality);
    let disposed = false;

    async function selectHighestQuality() {
        if (!hls || !provider || disposed) return;
        try {
            const adapter = await provider.getAdapter();
            const engine: HlsEngine | undefined = await adapter.getInternalPlayer();
            if (disposed || !engine?.levels.length) return;
            engineRef = engine;
            if (engine.media instanceof HTMLVideoElement) mediaElement = engine.media;
            if (appliedQuality !== quality) applyQuality(engine, quality);
        } catch {
            // The provider may have been destroyed while changing sources.
        }
    }

    function applyQuality(engine: HlsEngine, mode: typeof quality) {
        if (!engine.levels.length) return;
        const highest = engine.levels.reduce((best, level, index, levels) =>
            level.height > levels[best].height ||
            (level.height === levels[best].height && level.bitrate > levels[best].bitrate) ? index : best, 0);
        const lowest = engine.levels.reduce((best, level, index, levels) =>
            level.bitrate < levels[best].bitrate ? index : best, 0);
        appliedQuality = mode;
        engine.startLevel = mode === "auto" ? -1 : mode === "max" ? highest : lowest;
        engine.currentLevel = engine.startLevel;
    }

    function ready() {
        const element = player?.ref();
        if (!resumed && element && resumeAt > 0) {
            resumed = true;
            element.currentTime = Math.min(resumeAt, element.duration > 1 ? element.duration - 1 : resumeAt);
        }
        void selectHighestQuality();
        void resolveMediaElement();
    }

    function buffering(active: boolean) {
        window.clearTimeout(bufferTimer);
        if (active && hls && quality === "max") {
            bufferTimer = window.setTimeout(() => {
                if (!disposed && engineRef && engineRef.currentLevel !== -1) {
                    engineRef.currentLevel = -1;
                    onQualityFallback();
                }
            }, 12000);
        }
    }

    function handleError(event: CustomEvent) {
        const data = event.detail?.data;
        if (hls && data?.fatal === false) return;
        if (performance.now() - lastErrorAt < 200) return;
        lastErrorAt = performance.now();
        if (hls && data?.fatal === true && !retried && engineRef) {
            retried = true;
            if (data.type === "networkError") { engineRef.startLoad(); return; }
            if (data.type === "mediaError") { engineRef.recoverMediaError(); return; }
        }
        onError();
    }

    onDestroy(() => { disposed = true; listenMedia(undefined); stopEnhancement(); window.clearTimeout(bufferTimer); onPlaying(false); });
</script>

<Player bind:this={player} {autoplay} theme="dark" mediaTitle={title} on:vmPlaybackEnded={onEnded} on:vmError={handleError} on:vmPlaybackQualitiesChange={selectHighestQuality} on:vmPlaybackReady={ready} on:vmCurrentTimeChange={(event) => onTime(Number(event.detail))}
    on:vmDurationChange={(event) => onDuration(Number(event.detail))} on:vmPausedChange={(event) => onPlaying(!event.detail)} on:vmBufferingChange={(event) => buffering(Boolean(event.detail))}>
    {#if hls}
        <Hls bind:this={provider} libSrc={hlsLibraryUrl} on:vmError={handleError}>
            <source data-src={url} type="application/x-mpegURL" />
        </Hls>
    {:else}
        <Video bind:this={videoProvider}>
            <source data-src={url} />
        </Video>
    {/if}
    <DefaultUi />
</Player>

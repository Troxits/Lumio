<script lang="ts">
    import { onDestroy } from "svelte";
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
    let player: InstanceType<typeof Player>;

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
    let selected = false;
    let disposed = false;

    async function selectHighestQuality() {
        if (!hls || selected || !provider || disposed) return;
        try {
            const adapter = await provider.getAdapter();
            const engine: HlsEngine | undefined = await adapter.getInternalPlayer();
            if (disposed || selected || !engine?.levels.length) return;
            const highest = engine.levels.reduce((best, level, index, levels) =>
                level.height > levels[best].height ||
                (level.height === levels[best].height && level.bitrate > levels[best].bitrate) ? index : best, 0);
            selected = true;
            engine.startLevel = highest;
            engine.currentLevel = highest;
        } catch {
            // The provider may have been destroyed while changing sources.
        }
    }

    onDestroy(() => { disposed = true; });
</script>

<Player bind:this={player} {autoplay} theme="dark" mediaTitle={title} on:vmPlaybackEnded={onEnded} on:vmError={onError} on:vmPlaybackQualitiesChange={selectHighestQuality} on:vmPlaybackReady={selectHighestQuality}>
    {#if hls}
        <Hls bind:this={provider} libSrc={hlsLibraryUrl} on:vmError={onError}>
            <source data-src={url} type="application/x-mpegURL" />
        </Hls>
    {:else}
        <Video>
            <source data-src={url} />
        </Video>
    {/if}
    <DefaultUi />
</Player>

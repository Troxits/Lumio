<script lang="ts">
    import { onDestroy } from "svelte";
    import { cachedPoster, rememberPoster } from "./localCache";
    import { mediaTitle, posterUrl, type MediaItem } from "./media";

    export let item: MediaItem;

    let failedImage = "";
    let objectUrl = "";
    let request = 0;
    $: loadCached(poster);

    async function loadCached(url: string) {
        const id = ++request;
        if (objectUrl) URL.revokeObjectURL(objectUrl);
        objectUrl = "";
        if (!url) return;
        const blob = await cachedPoster(url);
        if (id === request && blob) objectUrl = URL.createObjectURL(blob);
    }

    onDestroy(() => {
        request++;
        if (objectUrl) URL.revokeObjectURL(objectUrl);
    });
    $: poster = posterUrl(item);
</script>

{#if poster && (objectUrl || failedImage !== poster)}
    <img src={objectUrl || poster} alt="" loading="lazy" decoding="async" class="h-full w-full object-cover"
        on:load={() => { if (!objectUrl) void rememberPoster(poster); }} on:error={() => { failedImage = poster; if (objectUrl) { URL.revokeObjectURL(objectUrl); objectUrl = ""; } }} />
{:else}
    <span aria-hidden="true">{Array.from(mediaTitle(item))[0]}</span>
{/if}

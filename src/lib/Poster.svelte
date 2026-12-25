<script lang="ts">
    import { mediaTitle, posterUrl, type MediaItem } from "./media";

    export let item: MediaItem;

    let failedImage = "";
    $: poster = posterUrl(item);
</script>

{#if poster && failedImage !== poster}
    <img src={poster} alt="" loading="lazy" decoding="async" class="h-full w-full object-cover"
        on:error={() => (failedImage = poster)} />
{:else}
    <span aria-hidden="true">{Array.from(mediaTitle(item))[0]}</span>
{/if}

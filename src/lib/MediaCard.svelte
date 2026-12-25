<script lang="ts">
    import { mediaTitle, type MediaItem } from "./media";
    import Poster from "./Poster.svelte";

    export let item: MediaItem;
    export let href: string;
    export let note = "";

    $: title = mediaTitle(item);
</script>

<a {href} class="group flex h-full flex-col overflow-hidden rounded-xl border lumio-surface-card
    hover:border-accent focus-visible:outline focus-visible:outline-2 focus-visible:outline-accent">
    <div class="grid aspect-[2/3] place-items-center overflow-hidden bg-zinc-950 text-4xl font-semibold text-zinc-700">
        <Poster {item} />
    </div>
    <div class="space-y-1 p-3">
        <h3 class="break-words text-sm font-semibold group-hover:text-white">{title}</h3>
        {#if item.year || item.score}
            <p class="text-xs text-zinc-400">{[item.year, item.score].filter(Boolean).join(" · ")}</p>
        {/if}
        {#if note}<p class="break-words text-xs text-zinc-400">{note}</p>{/if}
    </div>
</a>

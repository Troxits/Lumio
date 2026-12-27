<script lang="ts">
    import { mediaTitle, type MediaItem } from "./media";
    import RatingBadge from "./RatingBadge.svelte";
    import Poster from "./Poster.svelte";

    export let item: MediaItem;
    export let href: string;
    export let note = "";
    export let progress = 0;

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
        <RatingBadge {item} />
        {#if note}<p class="break-words text-xs text-zinc-400">{note}</p>{/if}
        {#if progress > 0}
            <div class="h-1.5 overflow-hidden rounded-full bg-zinc-800" role="progressbar" aria-label="Прогресс серии" aria-valuenow={Math.round(Math.min(1, progress) * 100)} aria-valuemin={0} aria-valuemax={100}>
                <div class="h-full rounded-full bg-accent" style:width={Math.min(1, progress) * 100 + "%"}></div>
            </div>
        {/if}
    </div>
</a>

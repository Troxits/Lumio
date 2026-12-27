<script lang="ts">
    import { onMount, onDestroy } from "svelte";
    import { ratingProviders, type SourceRating, type RatingProvider } from "./pluginHost";
    import type { MediaItem } from "./media";

    export let item: MediaItem;
    export let detailed = false;
    let element: HTMLElement;
    let visible = false;
    let list: SourceRating[] = [];
    let request = 0;
    let loading = false;
    let lastItem: MediaItem | undefined;
    let lastProvider: RatingProvider | undefined;

    function sync(provider: RatingProvider | undefined, target: MediaItem, active: boolean) {
        if (!active || !provider) {
            request++; list = []; loading = false; lastProvider = undefined; return;
        }
        if (lastItem === target && lastProvider === provider) return;
        lastItem = target; lastProvider = provider;
        const id = ++request;
        list = []; loading = true;
        void Promise.resolve().then(() => provider.getRatings(target)).then((ratings) => {
            if (id !== request) return;
            const unique = new Map<string, SourceRating>();
            for (const rating of ratings) {
                if (!rating.source) continue;
                const score = rating.score !== null && Number.isFinite(rating.score) && rating.score > 0 && rating.score <= 10 ? rating.score : null;
                unique.set(rating.source, { source: rating.source, score });
            }
            list = [...unique.values()];
        }).catch(() => {}).finally(() => { if (id === request) loading = false; });
    }

    $: sync($ratingProviders[0]?.provider, item, visible || detailed);
    $: available = list.filter((rating) => rating.score !== null);
    $: average = available.length ? available.reduce((sum, rating) => sum + (rating.score || 0), 0) / available.length : 0;
    onMount(() => {
        if (detailed || typeof IntersectionObserver === "undefined") { visible = true; return; }
        const observer = new IntersectionObserver((entries) => {
            if (entries.some((entry) => entry.isIntersecting)) { visible = true; observer.disconnect(); }
        }, { rootMargin: "80px" });
        observer.observe(element);
        return () => observer.disconnect();
    });
    onDestroy(() => { request++; });
</script>

<span bind:this={element} class="block">
    {#if $ratingProviders.length && list.length}
        {#if available.length}
            <span class="flex flex-wrap items-center gap-2 text-xs">
                <span class="rounded-md border border-zinc-700 px-2 py-1 font-semibold">★ {average.toFixed(1)} / 10</span>
                <span class="text-zinc-400">{list.length === 1 ? list[0].source : available.length + "/" + list.length + " источника"}</span>
            </span>
        {/if}
        {#if detailed}
            <span class="mt-2 flex flex-wrap gap-2">
                {#each list as rating (rating.source)}
                    <span class="rounded-md border lumio-surface-card px-3 py-1 text-sm">{rating.source} · {rating.score?.toFixed(1) ?? "нет оценки"}</span>
                {/each}
            </span>
        {/if}
    {:else if detailed && loading}
        <span class="text-xs text-zinc-400">Загружаем рейтинги…</span>
    {/if}
</span>

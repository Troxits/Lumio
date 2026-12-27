<script lang="ts">
    import { onDestroy } from "svelte";
    import { uniqueTitles } from "./libraryIdentity.js";
    import MediaCard from "./MediaCard.svelte";
    import ContentSwitch from "./ContentSwitch.svelte";
    import { activeLibrary, pluginsLoading } from "./pluginHost";
    import { playbackHistory, recordsForTitle, type PlaybackRecord } from "./playbackHistory";
    import { recentTitles } from "./recentTitles";
    import { errorText, matchesContent, watchPath, type ContentFilter, type LibraryRecord } from "./media";

    let content: ContentFilter = "all";
    const history = recentTitles();
    let progress: PlaybackRecord[] = [];
    void playbackHistory().then((items) => { progress = items; });
    function latest(item: LibraryRecord | typeof history[number], records: PlaybackRecord[]) {
        return recordsForTitle(records, item).sort((a, b) => b.updatedAt - a.updatedAt)[0];
    }
    function progressNote(record?: PlaybackRecord) {
        if (!record) return "";
        return (record.media === "movie" ? "" : "Серия " + record.episode + " · ") +
            (record.completed ? "Просмотрено" : Math.floor(record.position / 60) + " мин");
    }
    let visibleCount = 18;
    let libraryRequestId = 0;
    let watching: LibraryRecord[] = [];
    let watchingError = "";
    let watchingLoading = false;
    let libraryProvider: (typeof $activeLibrary)["provider"] | undefined;

    $: visibleItems = history.filter((item) => matchesContent(item, content));
    $: visibleWatching = watching.filter((item) => matchesContent(item, content));
    $: if ($activeLibrary?.provider !== libraryProvider) {
        libraryProvider = $activeLibrary?.provider;
        void loadWatching(libraryProvider);
    }

    async function loadWatching(provider = libraryProvider) {
        const id = ++libraryRequestId;
        watching = [];
        watchingError = "";
        watchingLoading = Boolean(provider);
        if (!provider) return;
        try {
            const records = await provider.list();
            if (id === libraryRequestId) watching = uniqueTitles(records).filter((item) => item.status === "watching");
        } catch (reason) {
            if (id === libraryRequestId) watchingError = errorText(reason);
        } finally {
            if (id === libraryRequestId) watchingLoading = false;
        }
    }

    onDestroy(() => { libraryRequestId++; });
</script>

<main class="mx-auto max-w-screen-xl space-y-6 p-4 sm:p-8" data-slot="plugin-slot">
    <h1 class="text-2xl font-bold" data-slot="header">Моя лента</h1>
    <ContentSwitch bind:value={content} />

    <section class="space-y-4" data-slot="continue-watching" aria-busy={watchingLoading || $pluginsLoading}>
        <h2 class="text-sm font-semibold">Сейчас смотрю</h2>
        {#if watchingLoading || $pluginsLoading}
            <p role="status" class="text-zinc-400">Загружаем библиотеку…</p>
        {:else if watchingError}
            <div role="alert" class="rounded-xl border border-red-800 bg-red-950/50 p-4 text-red-200">
                Не удалось прочитать библиотеку. {watchingError}
                <button type="button" class="ml-2 underline" on:click={() => loadWatching()}>Повторить</button>
            </div>
        {:else if visibleWatching.length}
            <div class="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-6">
                {#each visibleWatching as item (String(item.id))}
                    {@const last = latest(item, progress)}
                    <MediaCard {item} href={watchPath(item)} note={progressNote(last)} progress={last?.duration ? last.position / last.duration : 0} />
                {/each}
            </div>
        {:else}
            <p class="rounded-xl border border-zinc-800 bg-zinc-900 p-4 text-zinc-400">
                Нет тайтлов со статусом «Смотрю» для выбранного типа.
            </p>
        {/if}
    </section>
    <section class="space-y-4" data-slot="feed">
        <h2 class="text-sm font-semibold">Недавно открытые</h2>
        {#if visibleItems.length}
            <div class="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-6">
                {#each visibleItems.slice(0, visibleCount) as item (String(item.id))}
                    {@const last = latest(item, progress)}
                    <MediaCard {item} href={watchPath(item, "other", item.catalogKey)} note={progressNote(last)} progress={last?.duration ? last.position / last.duration : 0} />
                {/each}
            </div>
            {#if visibleItems.length > visibleCount}
                <button type="button" class="rounded-lg border border-zinc-700 px-4 py-2 hover:border-accent" on:click={() => visibleCount += 18}>
                    Показать ещё
                </button>
            {/if}
        {:else}
            <p class="rounded-xl border border-zinc-800 bg-zinc-900 p-4 text-zinc-400">История открытых тайтлов пока пуста.</p>
        {/if}
    </section>
</main>

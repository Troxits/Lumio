<script lang="ts">
    import { onDestroy } from "svelte";
    import { uniqueTitles } from "../lib/libraryIdentity.js";
    import { activeLibrary, libraryProviders, pluginsLoading, selectedLibraryKey } from "../lib/pluginHost";
    import { errorText, libraryStatuses, matchesContent, mediaTitle, watchPath, type ContentFilter, type LibraryRecord, type LibraryStatus } from "../lib/media";

    import ContentSwitch from "../lib/ContentSwitch.svelte";
    import Poster from "../lib/Poster.svelte";

    let content: ContentFilter = "all";
    let filter: LibraryStatus | "all" = "all";
    let records: LibraryRecord[] = [];
    let loading = false;
    let saving = "";
    let error = "";
    let loadId = 0;
    let transfer = false;
    let transferMessage = "";
    let importInput: HTMLInputElement;

    async function transferJson(file?: File) {
        const entry = selected;
        if (!entry || transfer || saving) return;
        const id = loadId;
        transfer = true;
        transferMessage = error = "";
        try {
            if (file && entry.provider.importJson) {
                const result = await entry.provider.importJson(await file.text());
                if (id !== loadId) return;
                await load(entry);
                transferMessage = "Добавлено: " + result.added + ". Обновлено: " + result.updated + ". Пропущено: " + result.skipped + ".";
            } else if (!file && entry.provider.exportJson) {
                const json = await entry.provider.exportJson();
                const url = URL.createObjectURL(new Blob([json], { type: "application/json" }));
                const link = document.createElement("a");
                link.href = url;
                link.download = "lumio-library.json";
                link.click();
                window.setTimeout(() => URL.revokeObjectURL(url), 1000);
            }
        } catch (reason) {
            if (id === loadId) error = errorText(reason);
        } finally {
            transfer = false;
        }
    }
    let previousProvider: (typeof selected)["provider"] | undefined;

    $: selected = $activeLibrary;
    $: visible = records.filter((record) => matchesContent(record, content) && (filter === "all" || record.status === filter));
    $: syncLibrary(selected);

    function syncLibrary(entry: typeof selected) {
        if (entry?.provider === previousProvider) return;
        previousProvider = entry?.provider;
        void load(entry);
    }

    async function load(entry = selected) {
        const id = ++loadId;
        saving = error = "";
        records = [];
        loading = Boolean(entry);
        if (!entry) return;
        try {
            const result = await entry.provider.list();
            if (id === loadId) records = uniqueTitles(result);
        } catch (reason) {
            if (id === loadId) error = "Не удалось прочитать библиотеку. " + errorText(reason);
        } finally {
            if (id === loadId) loading = false;
        }
    }

    async function changeStatus(record: LibraryRecord, input: HTMLSelectElement) {
        if (!selected || saving) return;
        const status = libraryStatuses.find((item) => item.id === input.value)?.id;
        if (!status || record.status === status) return;
        const id = loadId;
        saving = String(record.id);
        error = "";
        try {
            const saved = await selected.provider.upsert({ id: record.id, status });
            if (id === loadId) {
                records = records.map((item) => item.id === record.id ? { ...item, status, ...saved } : item);
            }
        } catch (reason) {
            input.value = record.status;
            if (id === loadId) error = "Не удалось сохранить статус. " + errorText(reason);
        } finally {
            if (id === loadId) saving = "";
        }
    }

    onDestroy(() => { loadId++; });
</script>

<main class="mx-auto max-w-5xl space-y-6 p-4 sm:p-8" data-slot="plugin-slot">
    <h1 class="text-2xl font-bold" data-slot="library-header">Библиотека</h1>
    {#if selected}
        <div class="flex flex-wrap gap-3" data-slot="library-tabs">
            {#if $libraryProviders.length > 1}
                <label class="grid gap-1 text-sm">
                    Хранилище
                    <select class="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2" value={selected.key}
                        on:change={(event) => selectedLibraryKey.set(event.currentTarget.value)}>
                        {#each $libraryProviders as entry (entry.key)}<option value={entry.key}>{entry.name}</option>{/each}
                    </select>
                </label>
            {/if}
            <label class="grid gap-1 text-sm">
                Статус
                <select class="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2" bind:value={filter}>
                    <option value="all">Все записи</option>
                    {#each libraryStatuses as status}<option value={status.id}>{status.label}</option>{/each}
                </select>
            </label>
        </div>
        <div class="flex flex-wrap gap-2">
            {#if selected.provider.importJson}
                <input type="file" accept=".json,application/json" hidden bind:this={importInput}
                    on:change={(event) => {
                        const file = event.currentTarget.files?.[0];
                        event.currentTarget.value = "";
                        if (file) void transferJson(file);
                    }} />
                <button class="rounded-lg border border-zinc-700 px-3 py-2 text-sm" disabled={transfer || loading || Boolean(saving)}
                    on:click={() => importInput.click()}>Импорт JSON</button>
            {/if}
            {#if selected.provider.exportJson}
                <button class="rounded-lg border border-zinc-700 px-3 py-2 text-sm" disabled={transfer || loading || Boolean(saving)}
                    on:click={() => transferJson()}>Экспорт JSON</button>
            {/if}
        </div>
        {#if transferMessage}<p role="status" class="text-sm text-zinc-300">{transferMessage}</p>{/if}
        <ContentSwitch bind:value={content} />
    {/if}
    {#if error}
        <div role="alert" class="rounded-xl border border-red-800 bg-red-950/50 p-4 text-red-200">
            {error}
            {#if records.length === 0}<button type="button" class="ml-2 underline" on:click={() => load()}>Повторить</button>{/if}
        </div>
    {/if}
    <section data-slot="library-grid" aria-busy={loading || $pluginsLoading}>
        {#if loading || (!selected && $pluginsLoading)}
            <p role="status" class="text-zinc-400">Загружаем библиотеку…</p>
        {:else if !selected}
            <p class="text-zinc-400">Подключите провайдер библиотеки в <a class="text-accent underline" href="#/plugins">плагинах</a>.</p>
        {:else if visible.length}
            <ul class="divide-y divide-zinc-800 overflow-hidden rounded-xl border lumio-surface-card">
                {#each visible as record (record.id)}
                    <li class="flex flex-wrap items-center justify-between gap-3 px-4 py-3">
                        <a class="flex min-w-0 items-center gap-3 break-words font-medium hover:text-accent" href={watchPath(record)}>
                            <span class="grid aspect-[2/3] w-10 shrink-0 place-items-center overflow-hidden rounded-lg bg-zinc-950 text-zinc-400">
                                <Poster item={record} />
                            </span>
                            <span class="min-w-0">{mediaTitle(record)}</span>
                        </a>
                        <select class="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2 text-sm disabled:opacity-60"
                            aria-label={"Статус: " + mediaTitle(record)} disabled={Boolean(saving) || transfer}
                            value={record.status} on:change={(event) => changeStatus(record, event.currentTarget)}>
                            {#each libraryStatuses as status}<option value={status.id}>{status.label}</option>{/each}
                        </select>
                    </li>
                {/each}
            </ul>
        {:else if !error}
            <p class="rounded-xl border border-zinc-800 bg-zinc-900 p-4 text-zinc-400">
                {records.length ? "Нет записей по выбранным фильтрам." : "Библиотека пуста."}
                {#if !records.length}<a class="text-accent underline" href="#/plugins">Управление библиотекой</a>{/if}
            </p>
        {/if}
    </section>
</main>

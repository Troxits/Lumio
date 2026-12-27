<script lang="ts">
    import { onDestroy } from "svelte";
    import { parseExternalImport } from "../lib/externalImport";
    import { playbackHistory, recordsForTitle, formatWatchTime, type PlaybackRecord } from "../lib/playbackHistory";
    import { titleAliases, uniqueTitles } from "../lib/libraryIdentity.js";
    import { activeLibrary, libraryProviders, pluginsLoading, selectedLibraryKey } from "../lib/pluginHost";
    import { errorText, libraryStatuses, matchesContent, mediaTitle, watchPath, type ContentFilter, type LibraryRecord, type LibraryStatus } from "../lib/media";

    import ContentSwitch from "../lib/ContentSwitch.svelte";
    import Poster from "../lib/Poster.svelte";

    let content: ContentFilter = "all";
    let filter: LibraryStatus | "all" = "all";
    let records: LibraryRecord[] = [];
    let progress: PlaybackRecord[] = [];
    let search = "";
    let sorting = "recent";
    let selectedIds = new Set<string>();
    let bulkStatus: LibraryStatus = "watching";
    let externalInput: HTMLInputElement;
    $: if (selected) void playbackHistory().then((items) => { progress = items; });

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
                const text = await file.text();
                const external = /\.(xml|csv)$/i.test(file.name) ? parseExternalImport(text, file.name) : null;
                let imported = external?.records;
                if (external) {
                    const existing = await entry.provider.list();
                    imported = external.records.map((incoming) => {
                        const aliases = titleAliases(incoming);
                        const previous = existing.find((item) => [...titleAliases(item)].some((key) => aliases.has(key)));
                        if (!previous) return incoming;
                        const old = previous as LibraryRecord & { watched_episodes?: number[]; total_episodes?: number };
                        const fresh = incoming as LibraryRecord & { watched_episodes?: number[]; total_episodes?: number };
                        return { ...old, ...fresh, id: old.id, user_rating: fresh.user_rating ?? old.user_rating,
                            watched_episodes: [...new Set([...(old.watched_episodes || []), ...(fresh.watched_episodes || [])])],
                            total_episodes: Math.max(old.total_episodes || 0, fresh.total_episodes || 0) };
                    });
                }
                const result = await entry.provider.importJson(external ? JSON.stringify(imported) : text);
                if (id !== loadId) return;
                await load(entry);
                transferMessage = "Добавлено: " + result.added + ". Обновлено: " + result.updated + ". Пропущено: " + (result.skipped + (external?.skipped || 0)) + ".";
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
    $: visible = records.filter((record) => matchesContent(record, content) && (filter === "all" || record.status === filter) &&
        (!search.trim() || mediaTitle(record).toLocaleLowerCase().includes(search.trim().toLocaleLowerCase())))
        .sort((a, b) => sorting === "name" ? mediaTitle(a).localeCompare(mediaTitle(b), "ru") :
            sorting === "rating" ? Number(b.user_rating || 0) - Number(a.user_rating || 0) :
            Number((b as LibraryRecord & { updated_at?: number }).updated_at || 0) - Number((a as LibraryRecord & { updated_at?: number }).updated_at || 0));
    $: syncLibrary(selected);

    function selectRecord(id: string) {
        const next = new Set(selectedIds);
        if (next.has(id)) next.delete(id); else next.add(id);
        selectedIds = next;
    }

    async function bulkChange(remove = false) {
        const entry = selected;
        if (!entry || saving || !selectedIds.size) return;
        if (remove && !window.confirm("Удалить выбранные записи из библиотеки?")) return;
        saving = "bulk";
        error = "";
        const failures: string[] = [];
        try {
            if (entry.provider.bulkUpdate) {
                try { await entry.provider.bulkUpdate([...selectedIds], { status: bulkStatus }, remove); }
                catch (reason) { failures.push(errorText(reason)); }
            } else {
                for (const id of selectedIds) {
                    try {
                        if (remove) await entry.provider.remove(id);
                        else await entry.provider.upsert({ id, status: bulkStatus });
                    } catch (reason) { failures.push(errorText(reason)); }
                }
            }
            selectedIds = new Set();
            await load(entry);
            if (failures.length) error = failures.join("\n");
        } finally { saving = ""; }
    }

    async function changeRating(record: LibraryRecord, value: string) {
        if (!selected || saving) return;
        const id = loadId;
        saving = String(record.id);
        try {
            const saved = await selected.provider.upsert({ id: record.id, user_rating: value ? Number(value) : null });
            if (id === loadId) records = records.map((item) => item.id === record.id ? { ...item, ...saved } : item);
        } catch (reason) { if (id === loadId) error = errorText(reason); }
        finally { if (id === loadId) saving = ""; }
    }

    function syncLibrary(entry: typeof selected) {
        if (entry?.provider === previousProvider) return;
        previousProvider = entry?.provider;
        selectedIds = new Set();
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
            <label class="grid gap-1 text-sm flex-1">
                Поиск
                <input type="search" bind:value={search} placeholder="Название" class="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2" />
            </label>
            <label class="grid gap-1 text-sm">
                Сортировка
                <select bind:value={sorting} class="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2">
                    <option value="recent">Недавно изменённые</option><option value="name">По названию</option><option value="rating">По оценке</option>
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
        {#if selected.provider.importJson}
            <details class="rounded-xl border lumio-surface-card p-3">
                <summary class="cursor-pointer text-sm font-semibold">Импорт из других сервисов</summary>
                <p class="mt-2 text-sm text-zinc-400">MAL XML или CSV со столбцами ID, title, status, score и watched_episodes. Время просмотра из импорта не вычисляется.</p>
                <input type="file" accept=".xml,.csv" hidden bind:this={externalInput}
                    on:change={(event) => {
                        const file = event.currentTarget.files?.[0];
                        event.currentTarget.value = "";
                        if (file) void transferJson(file);
                    }} />
                <button class="mt-3 rounded-lg border border-zinc-700 px-3 py-2 text-sm" disabled={transfer || loading || Boolean(saving)}
                    on:click={() => externalInput.click()}>Выбрать XML / CSV</button>
            </details>
        {/if}
        {#if transferMessage}<p role="status" class="text-sm text-zinc-300">{transferMessage}</p>{/if}
        <ContentSwitch bind:value={content} />
        {#if visible.length}
            <div class="flex flex-wrap items-center gap-2">
                <button class="rounded-lg border border-zinc-700 px-3 py-2 text-sm" disabled={Boolean(saving) || transfer}
                    on:click={() => (selectedIds = new Set(visible.map((item) => String(item.id))))}>Выбрать все видимые</button>
                {#if selectedIds.size}
                    <button class="text-sm underline" on:click={() => (selectedIds = new Set())}>Снять выбор ({selectedIds.size})</button>
                    <select aria-label="Статус выбранных записей" bind:value={bulkStatus} class="rounded-lg border border-zinc-700 bg-zinc-900 px-2 py-2 text-sm">
                        {#each libraryStatuses as status}<option value={status.id}>{status.label}</option>{/each}
                    </select>
                    <button class="rounded-lg border border-zinc-700 px-3 py-2 text-sm" disabled={Boolean(saving) || transfer} on:click={() => bulkChange()}>Применить статус</button>
                    <button class="rounded-lg border border-red-800 px-3 py-2 text-sm hover:bg-red-950" disabled={Boolean(saving) || transfer} on:click={() => bulkChange(true)}>Удалить выбранные</button>
                {/if}
            </div>
        {/if}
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
                    {@const watched = recordsForTitle(progress, record)}
                    {@const last = [...watched].sort((a, b) => b.updatedAt - a.updatedAt)[0]}
                    <li class="flex flex-wrap items-center justify-between gap-3 px-4 py-3">
                        <input type="checkbox" aria-label={"Выбрать " + mediaTitle(record)} checked={selectedIds.has(String(record.id))}
                            on:change={() => selectRecord(String(record.id))} disabled={Boolean(saving) || transfer} />
                        <a class="flex min-w-0 items-center gap-3 break-words font-medium hover:text-accent" href={watchPath(record)}>
                            <span class="grid aspect-[2/3] w-10 shrink-0 place-items-center overflow-hidden rounded-lg bg-zinc-950 text-zinc-400">
                                <Poster item={record} />
                            </span>
                            <span class="min-w-0">{mediaTitle(record)}
                                {#if watched.length}<span class="block text-xs text-zinc-400">{watched.filter((item) => item.completed).length} просмотрено · {formatWatchTime(watched.reduce((sum, item) => sum + item.seconds, 0))}</span>{/if}
                                {#if last?.duration}
                                    <span class="mt-1 block h-1.5 w-28 overflow-hidden rounded-full bg-zinc-800" role="progressbar" aria-label="Прогресс серии" aria-valuenow={Math.round(Math.min(1, last.position / last.duration) * 100)} aria-valuemin={0} aria-valuemax={100}>
                                        <span class="block h-full bg-accent" style:width={Math.min(1, last.position / last.duration) * 100 + "%"}></span>
                                    </span>
                                {/if}
                            </span>
                        </a>
                        <select aria-label={"Оценка " + mediaTitle(record)} value={record.user_rating ?? ""} disabled={Boolean(saving) || transfer}
                            class="rounded-lg border border-zinc-700 bg-zinc-900 px-2 py-2 text-sm" on:change={(event) => changeRating(record, event.currentTarget.value)}>
                            <option value="">Без оценки</option>
                            {#each Array.from({length: 10}, (_, i) => i + 1) as rating}<option value={rating}>{rating}</option>{/each}
                        </select>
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

<script lang="ts">
    import { onDestroy } from "svelte";
    import { titleAliases, uniqueTitles } from "./libraryIdentity.js";
    import { activeLibrary } from "./pluginHost";
    import { errorText, libraryStatuses, posterUrl, type LibraryRecord, type MediaItem, type MediaType } from "./media";

    export let item: MediaItem;
    export let media: MediaType;

    let record: LibraryRecord | undefined;
    let loading = false;
    let loadError = false;
    let saving = false;
    let error = "";
    let requestId = 0;
    let previous: { provider: typeof $activeLibrary; item: MediaItem; media: MediaType } | undefined;

    $: sync($activeLibrary, item, media);

    function findRecord(records: LibraryRecord[], current: MediaItem, type: MediaType) {
        const keys = titleAliases({ ...current, type });
        return uniqueTitles(records).find((entry) => [...titleAliases(entry)].some((key) => keys.has(key)));
    }

    function sync(provider: typeof $activeLibrary, current: MediaItem, type: MediaType) {
        if (previous?.provider?.provider === provider?.provider && previous?.item === current && previous.media === type) return;
        previous = { provider, item: current, media: type };
        void load(provider, current, type);
    }

    async function load(provider = $activeLibrary, current = item, type = media) {
        const id = ++requestId;
        record = undefined;
        error = "";
        loadError = false;
        saving = false;
        loading = Boolean(provider);
        if (!provider) return;
        try {
            const records = await provider.provider.list();
            if (id === requestId) record = findRecord(records, current, type);
        } catch (reason) {
            if (id === requestId) {
                loadError = true;
                error = "Не удалось прочитать библиотеку. " + errorText(reason);
            }
        } finally {
            if (id === requestId) loading = false;
        }
    }

    async function save(changes: Partial<LibraryRecord>): Promise<boolean> {
        const provider = $activeLibrary?.provider;
        if (!provider || saving || loading || loadError) return false;
        const id = requestId;
        const cover = record && posterUrl(record) ? "" : posterUrl(item);
        const patch: Partial<LibraryRecord> = record ? { id: record.id, ...changes } :
            { ...item, id: String(item.id), type: media, status: "planned", ...changes };
        if (cover) patch.poster_url = cover;
        saving = true;
        error = "";
        try {
            const updated = await provider.upsert(patch);
            if (id === requestId) record = updated;
            return true;
        } catch (reason) {
            if (id === requestId) error = "Не удалось сохранить запись. " + errorText(reason);
            return false;
        } finally {
            if (id === requestId) saving = false;
        }
    }

    async function changeStatus(input: HTMLSelectElement) {
        const status = libraryStatuses.find((choice) => choice.id === input.value)?.id;
        if (status && !await save({ status })) input.value = record?.status ?? "";
    }

    async function changeRating(input: HTMLSelectElement) {
        const value = input.value ? Number(input.value) : null;
        if (value !== null && (!Number.isInteger(value) || value < 1 || value > 10)) return;
        if (!await save({ user_rating: value })) input.value = String(record?.user_rating ?? "");
    }

    onDestroy(() => { requestId++; });
</script>

{#if $activeLibrary}
    <section aria-label="Тайтл в библиотеке" aria-busy={loading || saving} class="flex flex-wrap items-end gap-3">
        {#if loading}
            <p role="status" class="text-zinc-400">Читаем библиотеку…</p>
        {:else if loadError}
            <p role="alert" class="text-red-200">{error}</p>
            <button type="button" class="ml-2 underline" on:click={() => load()}>Повторить</button>
        {:else}
            {#if record}
                <label class="grid gap-1 text-sm">
                    Статус
                    <select class="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2" disabled={saving}
                        value={record.status} on:change={(event) => changeStatus(event.currentTarget)}>
                        {#each libraryStatuses as status}
                            <option value={status.id}>{status.id === "planned" ? "В планах" : status.label}</option>
                        {/each}
                    </select>
                </label>
                <label class="grid gap-1 text-sm">
                    Оценка
                    <select class="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2" disabled={saving}
                        value={record.user_rating ?? ""} on:change={(event) => changeRating(event.currentTarget)}>
                        <option value="">Без оценки</option>
                        {#each Array.from({ length: 10 }, (_, index) => index + 1) as rating}
                            <option value={rating}>{rating}</option>
                        {/each}
                    </select>
                </label>
            {:else}
                <button type="button" class="rounded-lg border border-zinc-700 px-4 py-2 hover:border-accent"
                    disabled={saving} on:click={() => save({})}>Добавить в библиотеку</button>
            {/if}
            {#if saving}<p role="status" class="text-zinc-400">Сохраняем…</p>{/if}
            {#if error}<p role="alert" class="text-red-200">{error}</p>{/if}
        {/if}
    </section>
{:else}
    <p class="text-zinc-400">
        Для статуса и оценки подключите провайдер библиотеки в <a class="text-accent underline" href="#/plugins">плагинах</a>.
    </p>
{/if}

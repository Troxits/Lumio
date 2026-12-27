<script lang="ts">
    import { onDestroy } from "svelte";
    import { querystring, replace } from "svelte-spa-router";
    import { cachedLoad } from "../lib/localCache";
    import MediaCard from "../lib/MediaCard.svelte";
    import { catalogs, pluginsLoading, type CatalogProvider, type CatalogQuery } from "../lib/pluginHost";
    import { errorText, watchPath, type MediaItem } from "../lib/media";

    let selectedKey = "";
    let searchInput = "";
    let search = "";
    let section: CatalogQuery["section"] = "popular";
    let items: MediaItem[] = [];
    let loading = false;
    let error = "";
    let cached = false;
    let requestId = 0;
    let lastQuery: { provider?: CatalogProvider; search: string; section: CatalogQuery['section'] } | undefined;

    $: catalogQuery = new URLSearchParams($querystring);
    $: requestedCatalog = catalogQuery.get("catalog");
    $: selected = $catalogs.find((catalog) => catalog.key === requestedCatalog || catalog.pluginId === requestedCatalog) ??
        $catalogs.find((catalog) => catalog.key === selectedKey) ?? $catalogs[0];
    $: syncCatalog(selected?.provider, search, section);

    function syncCatalog(provider: CatalogProvider | undefined, query: string, category: CatalogQuery["section"]) {
        if (lastQuery && lastQuery.provider === provider && lastQuery.search === query && lastQuery.section === category) return;
        lastQuery = { provider, search: query, section: category };
        void load(provider, query, category);
    }

    async function load(provider: CatalogProvider | undefined, query: string, category: CatalogQuery["section"], force = false) {
        const id = ++requestId;
        const key = selected?.key || "";
        items = [];
        error = "";
        cached = false;
        loading = Boolean(provider);
        if (!provider) return;
        try {
            const results = await cachedLoad("catalog:" + key + ":" + category + ":" + query, () => provider.getCatalog({
                section: category,
                search: query || undefined,
                status: category === "ongoing" ? "ongoing" : undefined,
            }), 10 * 60 * 1000, force, () => { if (id === requestId) cached = true; });
            if (id === requestId) items = results;
        } catch (reason) {
            if (id === requestId) error = errorText(reason);
        } finally {
            if (id === requestId) loading = false;
        }
    }

    function chooseCatalog(key: string) {
        selectedKey = key;
        if (requestedCatalog) {
            const query = new URLSearchParams(catalogQuery);
            query.set("catalog", key);
            void replace("/?" + query.toString());
        }
    }

    function chooseCategory(category: CatalogQuery["section"]) {
        search = searchInput = "";
        section = category;
    }

    onDestroy(() => { requestId++; });
</script>

<main class="mx-auto max-w-screen-xl space-y-6 p-4 sm:p-8" data-slot="plugin-slot">
    <h1 class="text-2xl font-bold" data-slot="home-hero">Каталог</h1>
    {#if selected}
        <form class="flex flex-wrap items-end gap-3" on:submit|preventDefault={() => {
            const next = searchInput.trim();
            if (next === search) void load(selected.provider, search, section, true);
            else search = next;
        }}>
            <label class="grid gap-1 text-sm">
                Каталог
                <select class="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2" value={selected.key}
                    on:change={(event) => chooseCatalog(event.currentTarget.value)}>
                    {#each $catalogs as catalog (catalog.key)}
                        <option value={catalog.key}>
                            {catalog.name}{catalog.scope === "anime" ? " · Аниме" : catalog.scope === "series" ? " · Сериалы и фильмы" : ""}
                        </option>
                    {/each}
                </select>
            </label>
            <label class="grid min-w-[12rem] flex-1 gap-1 text-sm">
                Поиск
                <input type="search" class="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2"
                    bind:value={searchInput} placeholder="Название" />
            </label>
            <button type="submit" class="rounded-lg bg-accent px-4 py-2 text-sm font-semibold hover:bg-accent_hover">
                Найти
            </button>
        </form>
        <div class="flex flex-wrap gap-2" aria-label="Раздел каталога">
            <button type="button" class="rounded-lg border border-zinc-700 px-3 py-2 text-sm aria-pressed:border-accent"
                aria-pressed={!search && section === "popular"} on:click={() => chooseCategory("popular")}>
                Популярное
            </button>
            <button type="button" class="rounded-lg border border-zinc-700 px-3 py-2 text-sm aria-pressed:border-accent"
                aria-pressed={!search && section === "ongoing"} on:click={() => chooseCategory("ongoing")}>
                Сейчас выходят
            </button>
            <button type="button" class="rounded-lg border border-zinc-700 px-3 py-2 text-sm" disabled={loading}
                on:click={() => load(selected.provider, search, section, true)}>Обновить</button>
        </div>
    {/if}

    {#if cached}<p class="text-xs text-zinc-400">Данные из локального кэша.</p>{/if}
    <section data-slot="catalog-grid" aria-busy={loading || $pluginsLoading}>
        {#if loading || (!selected && $pluginsLoading)}
            <p role="status" class="text-zinc-400">Загружаем каталог…</p>
        {:else if !selected}
            <p class="text-zinc-400">Активируйте плагин каталога в <a class="text-accent underline" href="#/plugins">настройках плагинов</a>.</p>
        {:else if error}
            <div role="alert" class="space-y-2 rounded-xl border border-red-800 bg-red-950/50 p-4 text-red-200">
                <p>Не удалось загрузить каталог. {error}</p>
                <button type="button" class="underline" on:click={() => load(selected.provider, search, section, true)}>Повторить</button>
            </div>
        {:else if !items.length}
            <p class="rounded-xl border border-zinc-800 bg-zinc-900 p-4 text-zinc-400">
                {search ? "По вашему запросу ничего не найдено." : "В этом разделе пока нет тайтлов."}
            </p>
        {:else}
            <div class="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-6">
                {#each items as item}
                    <MediaCard {item} href={watchPath(item, selected.scope, selected.key)} />
                {/each}
            </div>
        {/if}
    </section>
</main>

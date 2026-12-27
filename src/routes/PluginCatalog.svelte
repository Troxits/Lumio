<script lang="ts">
    import { onMount, tick } from "svelte";
    import { cachedLoad } from "../lib/localCache";
    import PluginCategoryIcon from "../lib/PluginCategoryIcon.svelte";
    import { open } from "@tauri-apps/api/dialog";
    import {
        installPlugg,
        importPluginsFolder,
        listPlugins,
        loadPluginCatalog,
        installCatalogPlugin,
        type PluginCatalogEntry,
    } from "../lib/pluginHost";

    const categories = ["Все", "Каталоги", "Плееры", "Темы", "Синхронизация", "Прочее"] as const;
    type Category = typeof categories[number];

    let plugins: Awaited<ReturnType<typeof listPlugins>> = [];
    let busy = false;
    let installingId = "";
    let loadingInstalled = true;
    let installedRequest = 0;
    let registryError = "";
    let cachedRegistry = false;
    let loadingRegistry = false;
    let registryRequest = 0;
    let disposed = false;
    let errorMessage = "";
    const registryKey = "lumio:plugin-registry";
    const defaultRegistry = "https://raw.githubusercontent.com/Troxits/Lumio-plugins/main/registry.json";
    const previousDefault = "https://github.com/Troxits/Lumio/releases/latest/download/registry.json";
    let registrySource = defaultRegistry;
    try {
        const saved = localStorage.getItem(registryKey);
        if (saved && saved !== previousDefault) registrySource = saved;
    } catch { /* use the default */ }
    let loadedSource = "";
    let registry: PluginCatalogEntry[] = [];
    let registryLoaded = false;
    let sourceOpen = false;
    let search = "";
    let category: Category = "Все";
    let updatesOnly = false;
    let detail: PluginCatalogEntry | null = null;
    let dialog: HTMLDialogElement;
    let copyMessage = "";

    $: rows = registry.map((entry) => ({ entry, category: pluginCategory(entry), status: registryStatus(entry, plugins) }));
    $: updates = rows.filter((row) => row.status === "Есть обновление").length;
    $: if (!updates) updatesOnly = false;
    $: query = normalize(search);
    $: visible = rows.filter((row) =>
        (category === "Все" || row.category === category) &&
        (!updatesOnly || row.status === "Есть обновление") &&
        (!query || normalize([row.entry.name, row.entry.description, row.entry.longDescription, row.entry.id].join(" ")).includes(query))
    );
    $: detailStatus = detail ? registryStatus(detail, plugins) : "";

    function normalize(value: string) {
        return value.normalize("NFKC").trim().toLocaleLowerCase("ru");
    }

    function pluginCategory(entry: PluginCatalogEntry): Exclude<Category, "Все"> {
        const name = normalize(entry.storeCategory || entry.category || "");
        if (["каталоги", "catalog", "catalogs", "catalogue"].includes(name)) return "Каталоги";
        if (["плееры", "player", "players"].includes(name)) return "Плееры";
        if (["темы", "темы и ui", "theme", "themes"].includes(name)) return "Темы";
        if (["синхронизация", "sync", "synchronization"].includes(name)) return "Синхронизация";
        const text = normalize(entry.id + " " + entry.name);
        if (/catalog|каталог|hentai.hub|хентай хаб/.test(text)) return "Каталоги";
        if (/player|плеер/.test(text)) return "Плееры";
        if (/theme|тема|lumio ui/.test(text)) return "Темы";
        if (/sync|синхрон|anilist/.test(text)) return "Синхронизация";
        return "Прочее";
    }

    async function loadRegistry(source = registrySource, force = true) {
        if (busy || disposed) return;
        const request = ++registryRequest;
        registrySource = source.trim();
        loadingRegistry = true;
        registryError = "";
        cachedRegistry = false;
        registryLoaded = false;
        registry = [];
        loadedSource = "";
        try {
            const entries = await cachedLoad("registry:" + source.trim(), () => loadPluginCatalog(source.trim()), 5 * 60 * 1000, force, () => { if (request === registryRequest) cachedRegistry = true; });
            if (request !== registryRequest || disposed) return;
            registry = entries;
            loadedSource = source.trim();
            try { localStorage.setItem(registryKey, loadedSource); } catch { /* catalog remains usable */ }
            registryLoaded = true;
        } catch (reason) {
            if (request === registryRequest && !disposed) registryError = "Не удалось загрузить каталог. " + describeError(reason);
        } finally {
            if (request === registryRequest) loadingRegistry = false;
        }
    }

    async function selectRegistryFile() {
        try {
            const file = await open({ multiple: false, filters: [{ name: "Каталог JSON", extensions: ["json"] }] });
            if (typeof file === "string") {
                sourceOpen = false;
                await loadRegistry(file);
            }
        } catch (reason) {
            errorMessage = describeError(reason);
        }
    }

    function registryStatus(entry: PluginCatalogEntry, installed: typeof plugins) {
        const match = installed.find((plugin) => plugin.id === entry.id);
        if (!match) return "Не установлен";
        const current = match.version.split(".").map(Number);
        const next = entry.version.split(".").map(Number);
        if (current.every(Number.isFinite) && next.every(Number.isFinite)) {
            for (let index = 0; index < Math.max(current.length, next.length); index++) {
                const difference = (next[index] || 0) - (current[index] || 0);
                if (difference > 0) return "Есть обновление";
                if (difference < 0) return "Установлен";
            }
        }
        if (match.version !== entry.version || (entry.contentSha256 && match.sha256 !== entry.contentSha256)) return "Есть обновление";
        return "Установлен";
    }

    function statusLabel(status: string) {
        return status === "Есть обновление" ? "Обновление" : status;
    }

    function actionLabel(status: string) {
        return status === "Есть обновление" ? "Обновить" : status === "Установлен" ? "Установлен" : "Установить";
    }

    async function installFromRegistry(entry: PluginCatalogEntry) {
        if (busy || loadingRegistry || registrySource.trim() !== loadedSource) return;
        busy = true;
        installingId = entry.id;
        errorMessage = "";
        try {
            await installCatalogPlugin(loadedSource, entry);
        } catch (reason) {
            errorMessage = "Не удалось установить пакет. " + describeError(reason);
        } finally {
            await refresh();
            installingId = "";
            busy = false;
        }
    }

    function describeError(error: unknown): string {
        return error instanceof Error ? error.message : String(error);
    }

    async function refresh() {
        const request = ++installedRequest;
        loadingInstalled = true;
        try {
            const result = await listPlugins();
            if (request === installedRequest && !disposed) plugins = result;
        } catch (error) {
            if (request === installedRequest && !disposed) {
                const message = "Не удалось загрузить список плагинов. " + describeError(error);
                errorMessage = errorMessage ? errorMessage + "\n" + message : message;
            }
        } finally {
            if (request === installedRequest) loadingInstalled = false;
        }
    }

    async function installFile() {
        errorMessage = "";
        busy = true;
        try {
            const selected = await open({
                multiple: false,
                title: "Выберите плагин",
                filters: [{ name: "Lumio plugins", extensions: ["plugg"] }],
            });
            if (!selected || typeof selected !== "string") return;
            try {
                await installPlugg(selected);
            } finally {
                await refresh();
            }
        } catch (error) {
            const message = describeError(error);
            errorMessage = errorMessage ? message + "\n" + errorMessage : message;
        } finally {
            busy = false;
        }
    }

    async function importFolder() {
        errorMessage = "";
        busy = true;
        try {
            const selected = await open({
                directory: true,
                multiple: false,
                title: "Выберите папку с плагинами",
            });
            if (!selected || typeof selected !== "string") return;
            try {
                await importPluginsFolder(selected);
            } finally {
                await refresh();
            }
        } catch (error) {
            errorMessage = `Не удалось импортировать папку: ${
                describeError(error)
            }`;
        } finally {
            busy = false;
        }
    }

    function formatSize(bytes?: number | null) {
        if (typeof bytes !== "number" || !Number.isFinite(bytes) || bytes < 0) return "Не указан";
        return bytes < 1024 ? bytes + " Б" : bytes < 1024 * 1024
            ? (bytes / 1024).toLocaleString("ru-RU", { maximumFractionDigits: 1 }) + " КБ"
            : (bytes / (1024 * 1024)).toLocaleString("ru-RU", { maximumFractionDigits: 1 }) + " МБ";
    }

    async function openDetails(entry: PluginCatalogEntry) {
        detail = entry;
        copyMessage = "";
        await tick();
        if (!disposed && !dialog.open) dialog.showModal();
    }

    function closeDetails() {
        if (dialog?.open) dialog.close();
        detail = null;
        copyMessage = "";
    }

    async function copyHash(entry: PluginCatalogEntry) {
        let copied = false;
        try {
            await navigator.clipboard.writeText(entry.sha256);
            copied = true;
        } catch {
            const input = document.createElement("textarea");
            input.value = entry.sha256;
            input.style.cssText = "position:fixed;left:-1000px;top:0;user-select:text";
            dialog.append(input);
            input.select();
            try { copied = document.execCommand("copy"); } catch { /* show the hash for manual copying */ }
            finally { input.remove(); }
        }
        if (detail?.id === entry.id) copyMessage = copied ? "SHA-256 скопирован" : "Не удалось скопировать. Выделите хеш вручную.";
    }

    function resetFilters() {
        search = "";
        category = "Все";
        updatesOnly = false;
    }

    onMount(() => {
        void refresh();
        void loadRegistry(registrySource, false);
        return () => { disposed = true; registryRequest++; installedRequest++; };
    });
</script>

<main class="store mx-auto min-h-screen max-w-screen-xl px-4 py-6 sm:px-8 sm:py-8">
    <div class="top-row">
        <a href="#/plugins" class="quiet-button back-link">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><path d="M19 12H5m7-7-7 7 7 7" stroke-linecap="round" stroke-linejoin="round"/></svg>
            Плагины
        </a>
        <details class="source" bind:open={sourceOpen}>
            <summary class="quiet-button">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true"><path d="M12 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7Z"/><path d="m9.5 3-.8 2.6-2 .9-2.5-.9L2.5 9l2 1.8v2.4l-2 1.8 1.7 3.4 2.5-.9 2 .9.8 2.6h5l.8-2.6 2-.9 2.5.9 1.7-3.4-2-1.8v-2.4l2-1.8-1.7-3.4-2.5.9-2-.9-.8-2.6z" stroke-linejoin="round"/></svg>
                Источник
                <svg class="chevron" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true"><path d="m4 6 4 4 4-4" stroke-linecap="round" stroke-linejoin="round"/></svg>
            </summary>
            <div class="source-panel lumio-surface-card">
                <label for="registry-url" class="text-sm font-semibold">Адрес реестра</label>
                <input id="registry-url" class="field" bind:value={registrySource} placeholder="https://.../registry.json" disabled={busy}
                    on:keydown={(event) => { if (event.key === "Enter") { sourceOpen = false; void loadRegistry(); } }} />
                <div class="flex flex-wrap gap-2">
                    <button class="accent-button" type="button" disabled={busy} on:click={() => { sourceOpen = false; void loadRegistry(); }}>Загрузить</button>
                    <button class="quiet-button" type="button" disabled={busy} on:click={() => (registrySource = defaultRegistry)}>По умолчанию</button>
                    <button class="quiet-button" type="button" disabled={busy} on:click={selectRegistryFile}>Локальный JSON</button>
                </div>
                <div class="local-actions">
                    <span class="text-xs text-zinc-400">Локальная установка</span>
                    <button class="quiet-button" type="button" disabled={busy} on:click={installFile}>Установить .plugg</button>
                    <button class="quiet-button" type="button" disabled={busy} on:click={importFolder}>Из папки</button>
                </div>
            </div>
        </details>
    </div>

    <header class="store-heading">
        <h1>Библиотека плагинов</h1>
        <p>Каталоги, плееры, темы и инструменты для вашего Lumio.</p>
    </header>

    <div class="toolbar">
        <div class="search-box">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><circle cx="10.8" cy="10.8" r="6.3"/><path d="m15.4 15.4 4.1 4.1" stroke-linecap="round"/></svg>
            <input bind:value={search} type="search" placeholder="Поиск плагинов" aria-label="Поиск по названию или описанию" />
            {#if search}<button class="clear-search" type="button" aria-label="Очистить поиск" on:click={() => (search = "")}>×</button>{/if}
        </div>
        <div class="filter-row" aria-label="Фильтры каталога">
            {#each categories as item}
                <button type="button" class="filter-chip" aria-pressed={category === item} on:click={() => (category = item)}>{item}</button>
            {/each}
            {#if updates}
                <button type="button" class="filter-chip update-chip" aria-pressed={updatesOnly} on:click={() => (updatesOnly = !updatesOnly)}>
                    Есть обновления <span class="chip-count">{updates}</span>
                </button>
            {/if}
        </div>
    </div>

    {#if errorMessage}
        <div role="alert" class="error-box mb-4">
            <span>{errorMessage}</span>
            <button type="button" class="quiet-button" on:click={() => (errorMessage = "")}>Закрыть</button>
        </div>
    {/if}

    <section class="catalog-results" aria-label="Доступные плагины" aria-busy={loadingRegistry}>
        {#if loadingRegistry}
            <p class="sr-only" role="status">Загружаем каталог…</p>
            <div class="catalog-grid" aria-hidden="true">
                {#each Array(6) as _}
                    <div class="plugin-card skeleton-card">
                        <div class="skeleton-top"><span class="skeleton-icon"></span><span class="skeleton-badge"></span></div>
                        <span class="skeleton-line title-line"></span>
                        <span class="skeleton-line short-line"></span>
                        <span class="skeleton-line"></span>
                        <span class="skeleton-line"></span>
                        <span class="skeleton-button"></span>
                    </div>
                {/each}
            </div>
        {:else if registryError}
            <div role="alert" class="empty-state error-state lumio-surface-card">
                <div class="empty-icon" aria-hidden="true">!</div>
                <h2>Каталог недоступен</h2>
                <p>{registryError}</p>
                <div class="flex flex-wrap justify-center gap-2">
                    <button class="accent-button" type="button" disabled={busy} on:click={() => loadRegistry()}>Повторить</button>
                    <button class="quiet-button" type="button" disabled={busy} on:click={() => (sourceOpen = true)}>Выбрать источник</button>
                </div>
            </div>
        {:else if registryLoaded}
            <div class="results-heading">
                <h2>Доступные плагины</h2>
                <span aria-live="polite">{cachedRegistry ? "Локальный кэш · " : ""}{visible.length} из {registry.length}</span>
            </div>
            {#if !visible.length}
                <div class="empty-state lumio-surface-card">
                    <div class="empty-icon" aria-hidden="true">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5"><circle cx="10.5" cy="10.5" r="6"/><path d="m15 15 5 5" stroke-linecap="round"/></svg>
                    </div>
                    <h2>{registry.length ? "Плагины не найдены" : "Каталог пока пуст"}</h2>
                    <p>{registry.length ? "Попробуйте другой запрос или сбросьте фильтры." : "В выбранном реестре пока нет доступных пакетов."}</p>
                    {#if registry.length}<button class="quiet-button" type="button" on:click={resetFilters}>Сбросить фильтры</button>
                    {:else}<button class="quiet-button" type="button" on:click={() => loadRegistry()}>Обновить</button>{/if}
                </div>
            {:else}
                <div class="catalog-grid">
                    {#each visible as row (row.entry.id)}
                        <article class="plugin-card lumio-surface-card" aria-busy={installingId === row.entry.id}>
                            <button type="button" class="card-main" on:click={() => openDetails(row.entry)} aria-label={"Подробнее: " + row.entry.name}>
                                <div class="card-top">
                                    <PluginCategoryIcon category={row.category} />
                                    <span class="status-badge" data-status={row.status}>{loadingInstalled ? "Проверка…" : statusLabel(row.status)}</span>
                                </div>
                                <div class="card-heading">
                                    <h3>{row.entry.name}</h3>
                                    <span class="version">v{row.entry.version}</span>
                                </div>
                                <span class="category-label">{row.category}{row.entry.nsfw ? " · 18+" : ""}</span>
                                <p class="card-description">{row.entry.description}</p>
                            </button>
                            <footer class="card-footer">
                                <button type="button" class={row.status === "Установлен" ? "installed-button" : "accent-button"} disabled={row.status === "Установлен" || busy || loadingInstalled || registrySource.trim() !== loadedSource}
                                    on:click={() => installFromRegistry(row.entry)}>
                                    {#if installingId === row.entry.id}
                                        <span class="spinner" aria-hidden="true"></span>{row.status === "Есть обновление" ? "Обновляем…" : "Устанавливаем…"}
                                    {:else if row.status === "Установлен"}
                                        <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><path d="m4 10 4 4 8-8" stroke-linecap="round" stroke-linejoin="round"/></svg> Установлен
                                    {:else}
                                        {actionLabel(row.status)}
                                    {/if}
                                </button>
                            </footer>
                        </article>
                    {/each}
                </div>
            {/if}
        {/if}
    </section>
</main>

<dialog bind:this={dialog} on:close={() => { detail = null; copyMessage = ""; }} class="detail-dialog lumio-surface-card" aria-labelledby="plugin-detail-title">
    {#if detail}
        <div class="detail-header">
            <PluginCategoryIcon category={pluginCategory(detail)} />
            <div class="min-w-0 flex-1">
                <h2 id="plugin-detail-title">{detail.name}</h2>
                <p class="text-sm text-zinc-400">{pluginCategory(detail)} · v{detail.version}</p>
            </div>
            <button type="button" class="close-button" aria-label="Закрыть подробности" on:click={closeDetails}>×</button>
        </div>
        <div class="detail-body">
            <p class="detail-description">{detail.longDescription || detail.description}</p>
            <dl class="detail-meta">
                <div><dt>Автор / издатель</dt><dd>{detail.author || "Не указан"}</dd></div>
                <div><dt>Версия</dt><dd>v{detail.version}</dd></div>
                <div><dt>Размер</dt><dd>{formatSize(detail.sizeBytes)}</dd></div>
                <div><dt>Статус</dt><dd>{statusLabel(detailStatus)}</dd></div>
            </dl>
            {#if detail.capabilities?.length}
                <section class="detail-section">
                    <h3>Возможности</h3>
                    <ul>{#each detail.capabilities as capability}<li>{capability}</li>{/each}</ul>
                </section>
            {/if}
            <section class="detail-section">
                <h3>Разрешённые домены по реестру</h3>
                {#if detail.allowedDomains?.length}
                    <div class="domain-list">{#each detail.allowedDomains as domain}<span>{domain}</span>{/each}</div>
                {:else}
                    <p class="text-sm text-zinc-400">{detail.allowedDomains ? "Сетевой доступ не заявлен." : "Нет сведений в реестре."}</p>
                {/if}
            </section>
            <section class="detail-section">
                <div class="flex items-center justify-between gap-2">
                    <h3>SHA-256</h3>
                    <button type="button" class="quiet-button text-xs" on:click={() => detail && copyHash(detail)}>Копировать</button>
                </div>
                <code class="hash">{detail.sha256}</code>
                {#if copyMessage}<p role="status" class="mt-1 text-xs text-zinc-400">{copyMessage}</p>{/if}
            </section>
            {#if errorMessage}<p role="alert" class="error-box">{errorMessage}</p>{/if}
        </div>
        <footer class="detail-footer">
            <button type="button" class="quiet-button" on:click={closeDetails}>Закрыть</button>
            <button type="button" class={detailStatus === "Установлен" ? "installed-button" : "accent-button"} disabled={detailStatus === "Установлен" || busy || loadingInstalled || loadingRegistry || registrySource.trim() !== loadedSource}
                on:click={() => detail && installFromRegistry(detail)}>
                {#if installingId === detail.id}<span class="spinner" aria-hidden="true"></span> {detailStatus === "Есть обновление" ? "Обновляем…" : "Устанавливаем…"}
                {:else}{actionLabel(detailStatus)}{/if}
            </button>
        </footer>
    {/if}
</dialog>

<style>
    .store { color: var(--lumio-text); }
    .top-row { display: flex; align-items: center; justify-content: space-between; gap: 1rem; }
    .quiet-button, .accent-button, .installed-button {
        display: inline-flex; align-items: center; justify-content: center; gap: .45rem;
        border-radius: .65rem; min-height: 2.4rem; padding: .5rem .85rem;
        font-size: .85rem; font-weight: 600; transition: background .18s, border-color .18s, color .18s;
    }
    .quiet-button { border: 1px solid var(--lumio-outline); background: var(--lumio-card); color: var(--lumio-text); }
    .quiet-button:hover:not(:disabled) { border-color: var(--accent); background: var(--accent-soft); }
    .quiet-button svg { width: 1.1rem; height: 1.1rem; }
    .accent-button { border: 1px solid transparent; background: var(--accent); color: var(--on-accent); }
    .accent-button:hover:not(:disabled) { background: var(--accent-hover); color: var(--on-accent-hover); }
    .installed-button { background: color-mix(in srgb, var(--lumio-card) 86%, #22c55e); border: 1px solid color-mix(in srgb, #22c55e 35%, var(--lumio-outline)); color: #a7f3d0; }
    .installed-button svg { width: 1rem; height: 1rem; }
    button:disabled:not(.installed-button) { opacity: .58; cursor: default; }
    button:focus-visible, a:focus-visible, summary:focus-visible, input:focus-visible { outline: 2px solid var(--accent); outline-offset: 3px; }
    .source { position: relative; z-index: 20; }
    .source summary { cursor: pointer; list-style: none; }
    .source summary::-webkit-details-marker { display: none; }
    .source .chevron { width: .9rem; height: .9rem; transition: transform .18s; }
    .source[open] .chevron { transform: rotate(180deg); }
    .source-panel {
        position: absolute; right: 0; top: calc(100% + .5rem); width: min(25rem, calc(100vw - 2rem));
        display: grid; gap: .8rem; padding: 1rem; border: 1px solid var(--lumio-outline);
        border-radius: .85rem; box-shadow: 0 12px 35px rgb(0 0 0 / 40%);
    }
    .field { width: 100%; min-width: 0; border: 1px solid var(--lumio-outline); border-radius: .6rem; padding: .65rem .75rem; background: var(--lumio-surface); color: var(--lumio-text); }
    .local-actions { padding-top: .75rem; border-top: 1px solid var(--lumio-outline); display: flex; flex-wrap: wrap; align-items: center; gap: .5rem; }
    .local-actions > span { flex-basis: 100%; }
    .store-heading { margin: 1.8rem 0 1.5rem; }
    .store-heading h1 { font-size: clamp(1.9rem, 3.2vw, 2.65rem); line-height: 1.15; font-weight: 750; letter-spacing: -.035em; }
    .store-heading p { margin-top: .55rem; font-size: .95rem; line-height: 1.5; color: var(--lumio-text-secondary); }
    .toolbar { display: grid; gap: 1rem; padding-bottom: 1.4rem; }
    .search-box { display: flex; align-items: center; gap: .65rem; border: 1px solid var(--lumio-outline); background: var(--lumio-card); border-radius: .75rem; padding: 0 .85rem; }
    .search-box:focus-within { border-color: var(--accent); box-shadow: 0 0 0 2px var(--accent-soft); }
    .search-box > svg { width: 1.2rem; height: 1.2rem; flex-shrink: 0; color: var(--lumio-text-secondary); }
    .search-box input { flex: 1; min-width: 0; color: var(--lumio-text); background: transparent; padding: .85rem 0; outline: none; }
    .search-box input::-webkit-search-cancel-button { display: none; }
    .clear-search { font-size: 1.5rem; color: var(--lumio-text-secondary); line-height: 1; padding: .25rem; }
    .filter-row { display: flex; flex-wrap: wrap; align-items: center; gap: .5rem; }
    .filter-chip { border: 1px solid var(--lumio-outline); color: var(--lumio-text-secondary); background: var(--lumio-card); border-radius: 999px; padding: .45rem .85rem; font-size: .82rem; font-weight: 600; display: inline-flex; align-items: center; gap: .4rem; transition: border-color .18s, background .18s; }
    .filter-chip:hover { border-color: var(--accent); color: var(--lumio-text); }
    .filter-chip[aria-pressed="true"] { border-color: var(--accent); background: var(--accent); color: var(--on-accent); }
    .update-chip[aria-pressed="false"] { color: var(--lumio-text); border-color: var(--accent-border); }
    .chip-count { font-size: .7rem; border-radius: 999px; background: var(--accent-soft); padding: .1rem .35rem; }
    .results-heading { display: flex; justify-content: space-between; align-items: center; gap: .7rem; margin-bottom: .85rem; }
    .results-heading h2 { font-size: 1rem; font-weight: 650; }
    .results-heading span { font-size: .8rem; color: var(--lumio-text-secondary); }
    .catalog-grid { display: grid; grid-template-columns: minmax(0, 1fr); gap: 1rem; }
    @media(min-width: 640px) { .catalog-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
    @media(min-width: 1024px) { .catalog-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
    .plugin-card { display: flex; flex-direction: column; min-width: 0; border: 1px solid var(--lumio-outline); border-radius: 1rem; overflow: hidden; transition: border-color .18s, transform .18s, box-shadow .18s; }
    .plugin-card:hover { border-color: var(--accent); transform: translateY(-2px); box-shadow: 0 8px 24px rgb(0 0 0 / 22%), 0 0 0 1px var(--accent-soft); }
    .card-main { display: flex; flex-direction: column; align-items: flex-start; text-align: left; width: 100%; flex: 1; padding: 1.15rem; }
    .card-main:focus-visible { outline-offset: -3px; }
    .card-top { width: 100%; display: flex; align-items: flex-start; justify-content: space-between; gap: .75rem; margin-bottom: 1rem; }
    .status-badge { border-radius: 999px; padding: .3rem .6rem; font-size: .7rem; line-height: 1.3; font-weight: 600; border: 1px solid var(--lumio-outline); color: var(--lumio-text-secondary); white-space: nowrap; }
    .status-badge[data-status="Установлен"] { background: color-mix(in srgb, #22c55e 13%, var(--lumio-card)); border-color: #166534; color: #a7f3d0; }
    .status-badge[data-status="Есть обновление"] { background: var(--accent); color: var(--on-accent); border-color: var(--accent); }
    .card-heading { display: flex; flex-wrap: wrap; align-items: baseline; gap: .45rem; }
    .card-heading h3 { font-size: 1.08rem; line-height: 1.4; font-weight: 700; overflow-wrap: anywhere; }
    .version { flex-shrink: 0; font-size: .75rem; color: var(--lumio-text-secondary); font-weight: 500; }
    .category-label { color: var(--lumio-text-secondary); font-size: .76rem; margin-top: .3rem; }
    .card-description { display: -webkit-box; -webkit-line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; font-size: .9rem; color: var(--lumio-text-secondary); line-height: 1.55; margin: .75rem 0 .25rem; min-height: 2.8em; }
    .card-footer { padding: .25rem 1.15rem 1.15rem; }
    .card-footer > button { width: 100%; }
    .empty-state { text-align: center; padding: 2.5rem 1.2rem; display: flex; align-items: center; flex-direction: column; gap: .8rem; border: 1px solid var(--lumio-outline); border-radius: 1rem; }
    .empty-state h2 { font-size: 1.1rem; font-weight: 650; }
    .empty-state p { max-width: 37rem; white-space: pre-line; overflow-wrap: anywhere; color: var(--lumio-text-secondary); font-size: .9rem; line-height: 1.5; }
    .empty-icon { display: grid; place-items: center; width: 3.1rem; height: 3.1rem; border-radius: 1rem; color: var(--accent); background: var(--accent-soft); font-size: 1.7rem; font-weight: 700; }
    .empty-icon svg { width: 1.7rem; height: 1.7rem; }
    .error-state .empty-icon { color: #fca5a5; background: #7f1d1d50; }
    .error-box { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: .7rem; padding: .8rem 1rem; border-radius: .65rem; border: 1px solid #991b1b; background: #7f1d1b33; color: #fecaca; font-size: .85rem; white-space: pre-line; overflow-wrap: anywhere; }
    .skeleton-card { padding: 1.15rem; gap: .75rem; background: var(--lumio-card); border-color: var(--lumio-outline); }
    .skeleton-card:hover { transform: none; border-color: var(--lumio-outline); box-shadow: none; }
    .skeleton-top { display: flex; justify-content: space-between; align-items: flex-start; margin-bottom: .35rem; }
    .skeleton-icon, .skeleton-badge, .skeleton-line, .skeleton-button { display: block; background: color-mix(in srgb, var(--lumio-card) 75%, var(--lumio-outline)); animation: pulse 1.6s ease-in-out infinite; }
    .skeleton-icon { width: 3.1rem; height: 3.1rem; border-radius: .85rem; }
    .skeleton-badge { width: 5.7rem; height: 1.25rem; border-radius: 999px; }
    .skeleton-line { width: 94%; height: .7rem; border-radius: .3rem; }
    .title-line { width: 66%; height: 1rem; }
    .short-line { width: 35%; }
    .skeleton-button { width: 100%; height: 2.4rem; border-radius: .65rem; margin-top: .8rem; }
    .spinner { display: inline-block; width: 1rem; height: 1rem; border-radius: 999px; border: 2px solid currentColor; border-right-color: transparent; animation: spin .7s linear infinite; }
    .detail-dialog { margin: auto; width: min(35rem, calc(100vw - 2rem)); max-height: 90vh; padding: 0; color: var(--lumio-text); border: 1px solid var(--lumio-outline); border-radius: 1rem; box-shadow: 0 20px 70px rgb(0 0 0 / 50%); overflow: auto; }
    .detail-dialog::backdrop { background: rgb(0 0 0 / 63%); backdrop-filter: blur(4px); }
    .detail-header { display: flex; align-items: center; gap: .85rem; padding: 1.25rem; border-bottom: 1px solid var(--lumio-outline); }
    .detail-header h2 { font-size: 1.25rem; font-weight: 700; line-height: 1.25; overflow-wrap: anywhere; }
    .detail-header p { margin-top: .35rem; }
    .close-button { flex-shrink: 0; display: grid; place-items: center; width: 2rem; height: 2rem; border-radius: .4rem; font-size: 1.5rem; color: var(--lumio-text-secondary); }
    .close-button:hover { background: var(--accent-soft); color: var(--lumio-text); }
    .detail-body { display: grid; gap: 1.2rem; padding: 1.25rem; }
    .detail-description { color: var(--lumio-text); line-height: 1.65; font-size: .9rem; overflow-wrap: anywhere; white-space: pre-line; }
    .detail-meta { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: .75rem; background: var(--lumio-surface); padding: .85rem; border-radius: .7rem; }
    .detail-meta dt { font-size: .73rem; color: var(--lumio-text-secondary); }
    .detail-meta dd { margin-top: .2rem; font-weight: 600; font-size: .88rem; overflow-wrap: anywhere; }
    .detail-section { display: grid; gap: .5rem; }
    .detail-section h3 { font-size: .88rem; font-weight: 650; }
    .detail-section ul { list-style: disc; margin-left: 1.15rem; display: grid; gap: .3rem; color: var(--lumio-text-secondary); font-size: .85rem; }
    .domain-list { display: flex; flex-wrap: wrap; gap: .4rem; }
    .domain-list span { border: 1px solid var(--lumio-outline); padding: .25rem .55rem; border-radius: .4rem; color: var(--lumio-text-secondary); font-size: .75rem; }
    .hash { display: block; user-select: text; overflow-wrap: anywhere; background: var(--lumio-surface); color: var(--lumio-text-secondary); padding: .7rem; font-size: .75rem; border-radius: .5rem; }
    .detail-footer { position: sticky; bottom: 0; display: flex; justify-content: flex-end; gap: .6rem; padding: 1rem 1.25rem; border-top: 1px solid var(--lumio-outline); background: var(--lumio-card); }
    @keyframes pulse { 50% { opacity: .5; } }
    @keyframes spin { to { transform: rotate(360deg); } }
    @media(prefers-reduced-motion: reduce) { .plugin-card, .quiet-button, .accent-button, .filter-chip, .chevron { transition: none; } .plugin-card:hover { transform: none; } .skeleton-icon, .skeleton-badge, .skeleton-line, .skeleton-button, .spinner { animation: none; } }
</style>

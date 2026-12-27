<script lang="ts">
    import { onMount, onDestroy } from "svelte";
    import {
        listPlugins,
        togglePlugin,
        uninstallPlugg,
        pluginErrors,
        pluginSettings,
    } from "../lib/pluginHost";

    let plugins: Awaited<ReturnType<typeof listPlugins>> = [];
    const categories = [
        { title: "Аниме", ids: ["catalog", "kodik-player", "anilist-sync", "hentai-hub", "rating-aggregator"] },
        { title: "Сериалы", ids: ["series-catalog", "series-player"] },
        { title: "Общие / Инструменты", ids: ["local-db", "discord-rpc", "release-tracker", "skip-markers", "video-upscaler"] },
        { title: "Темы и UI", ids: ["theme-ui", "theme-ui-fade"] },
    ];
    const categorized = new Set(categories.flatMap((category) => category.ids));

    $: groups = [
        ...categories.map(({ title, ids }) => ({ title, items: plugins.filter((plugin) => ids.includes(plugin.id)) })),
        { title: "Прочие", items: plugins.filter((plugin) => !categorized.has(plugin.id)) },
    ].filter((group) => group.items.length);

    let busy = false;
    let errorMessage = "";
    let settingsOpen: { pluginId: string; node: HTMLElement; cleanup?: () => void } | null = null;
    $: if (settingsOpen && !$pluginSettings[settingsOpen.pluginId]) closeSettings();

    function describeError(error: unknown): string {
        return error instanceof Error ? error.message : String(error);
    }

    async function refresh() {
        try {
            plugins = await listPlugins();
        } catch (error) {
            const message = "Не удалось загрузить список плагинов. " + describeError(error);
            errorMessage = errorMessage ? errorMessage + "\n" + message : message;
        }
    }

    async function setEnabled(plugin: (typeof plugins)[number]) {
        errorMessage = "";
        busy = true;
        try {
            try {
                await togglePlugin(plugin, !plugin.enabled);
            } finally {
                await refresh();
            }
        } catch (error) {
            errorMessage = `Не удалось изменить состояние плагина: ${
                describeError(error)
            }`;
        } finally {
            busy = false;
        }
    }

    async function remove(plugin: (typeof plugins)[number]) {
        errorMessage = "";
        busy = true;
        try {
            await uninstallPlugg(plugin.id);
            await refresh();
        } catch (error) {
            errorMessage = `Не удалось удалить плагин: ${
                describeError(error)
            }`;
        } finally {
            busy = false;
        }
    }

    async function manageGroup(items: typeof plugins, removeAll = false) {
        if (busy) return;
        if (removeAll && !window.confirm("Удалить все плагины этой категории?")) return;
        errorMessage = "";
        busy = true;
        const enabled = !items.every((plugin) => plugin.enabled);
        try {
            for (const plugin of items) {
                try {
                    if (removeAll) await uninstallPlugg(plugin.id);
                    else if (plugin.enabled !== enabled) await togglePlugin(plugin, enabled);
                } catch (reason) {
                    errorMessage += plugin.name + ": " + describeError(reason) + "\n";
                }
            }
        } finally {
            await refresh();
            busy = false;
        }
    }

    function closeSettings() {
        if (!settingsOpen) return;
        const { node, cleanup } = settingsOpen;
        settingsOpen = null;
        try {
            cleanup?.();
        } catch (_) {}
        node.remove();
    }

    function openPluginSettings(plugin: (typeof plugins)[number]) {
        const render = $pluginSettings[plugin.id];
        if (!render) {
            errorMessage = `У плагина "${plugin.name}" нет настроек`;
            return;
        }
        closeSettings();
        const node = document.createElement("div");
        node.style.cssText =
            "position:fixed;inset:0;z-index:99999;background:rgba(0,0,0,0.92);display:flex;align-items:center;justify-content:center;padding:1rem;backdrop-filter:blur(8px);";
        const panel = document.createElement("div");
        panel.id = "plugins-settings-panel";
        panel.style.cssText =
            "background:var(--lumio-card);border:1px solid var(--lumio-outline);border-radius:12px;padding:1.5rem;max-width:480px;width:100%;max-height:90vh;overflow-y:auto;position:relative;box-shadow:0 25px 50px -12px rgba(0,0,0,0.5);";
        const closeBtn = document.createElement("button");
        closeBtn.type = "button";
        closeBtn.textContent = "✕";
        closeBtn.style.cssText =
            "position:absolute;top:8px;right:12px;background:none;border:none;color:var(--text-main,#fff);cursor:pointer;font-size:1.25rem;z-index:100000;";
        closeBtn.onclick = closeSettings;
        node.addEventListener("click", (e) => {
            if (e.target === node) closeSettings();
        });
        panel.appendChild(closeBtn);
        let cleanup: ReturnType<typeof render>;
        try {
            cleanup = render(panel);
        } catch (error) {
            errorMessage = "Не удалось открыть настройки. " + describeError(error);
            return;
        }
        settingsOpen = { pluginId: plugin.id, node, cleanup: typeof cleanup === "function" ? cleanup : undefined };
        node.appendChild(panel);
        document.body.appendChild(node);
    }

    function handleWindowKeydown(e: KeyboardEvent) {
        if (e.key === "Escape" && settingsOpen) closeSettings();
    }

    onMount(() => { void refresh(); });

    onDestroy(closeSettings);
</script>

<svelte:window on:keydown={handleWindowKeydown} />

<main class="min-h-screen bg-zinc-950 p-8 text-zinc-100">
    <style>
        #plugins-settings-panel input {
            width: 100% !important;
            box-sizing: border-box !important;
            background: #18181b !important;
            color: #fff !important;
            border: 1px solid #3f3f46 !important;
            border-radius: 8px;
            padding: 6px 10px;
        }
        .accent-btn {
            background: var(--accent);
            color: var(--on-accent);
        }
        .accent-btn:hover {
            background: var(--accent-hover);
        }
        .accent-border {
            border-color: var(--border-color);
        }
        .accent-border:hover {
            border-color: var(--accent);
        }
        .accent-link {
            color: var(--accent);
        }
        .accent-link:hover {
            color: var(--accent-hover);
        }
        .accent-delete {
            color: var(--accent);
            transition: background-color 150ms, color 150ms, border-color 150ms;
        }
        .accent-delete:hover:enabled {
            background: #991b1b;
            border-color: #ef4444;
            color: #fff;
        }
    </style>

    <div class="flex items-center justify-between">
        <h1 class="text-2xl font-bold">Плагины</h1>
        <button
            type="button"
            on:click={() => (window.location.hash = "#/")}
            class="accent-border rounded-lg border border-zinc-700 px-4 py-2 text-sm font-semibold"
        >
            ← На главную
        </button>
    </div>

    <div class="mt-5 flex gap-3">
        <a href="#/plugins/catalog" class="accent-btn rounded-lg px-4 py-2 font-semibold">
            Библиотека плагинов
        </a>
    </div>

    {#if errorMessage}
        <div role="alert" class="mt-4 whitespace-pre-line rounded-lg border border-red-700 bg-red-950/50 px-4 py-3 text-sm text-red-200">
            {errorMessage}
        </div>
    {/if}

    {#if plugins.length === 0}
        <p class="mt-8 text-zinc-400">Установленные плагины отсутствуют.</p>
    {:else}
        {#each groups as group (group.title)}
            <section class="mt-6" aria-label={group.title}>
                <div class="divide-y divide-zinc-800 overflow-hidden rounded-xl border lumio-surface-card">
                    <div class="flex flex-wrap items-center justify-between gap-2 px-4 py-3">
                        <h2 class="text-sm font-semibold">{group.title}</h2>
                        <div class="flex flex-wrap gap-2">
                            <button class="rounded-lg border border-zinc-700 px-2.5 py-1.5 text-xs" disabled={busy}
                                on:click={() => manageGroup(group.items)}>
                                {group.items.every((plugin) => plugin.enabled) ? "Выключить все" : "Включить все"}
                            </button>
                            <button class="accent-delete rounded-lg border border-zinc-700 px-2.5 py-1.5 text-xs" disabled={busy}
                                on:click={() => manageGroup(group.items, true)}>Удалить все</button>
                        </div>
                    </div>
                    {#each group.items as plugin (plugin.id)}
                        <div class="flex items-center justify-between gap-4 px-4 py-3">
                            <div class="min-w-0">
                                <div class="font-semibold">{plugin.name}</div>
                                <div class="text-xs text-zinc-500">{plugin.id} · {plugin.version}</div>
                                {#if $pluginErrors[plugin.id]}
                                    <p class="mt-1 rounded-lg border border-red-800 bg-red-950/40 px-3 py-1 text-xs text-red-300">
                                        Ошибка: {$pluginErrors[plugin.id]}
                                    </p>
                                {/if}
                            </div>
                            <div class="flex items-center gap-2">
                                {#if $pluginSettings[plugin.id]}
                                    <button type="button" on:click={() => openPluginSettings(plugin)} disabled={busy} class="rounded-lg border border-zinc-700 px-2.5 py-1.5 text-xs">
                                        Настройки
                                    </button>
                                {/if}
                                <button
                                    class="rounded-lg border border-zinc-700 px-2.5 py-1.5 text-xs"
                                    on:click={() => setEnabled(plugin)}
                                    disabled={busy}
                                >
                                    {plugin.enabled ? "Выкл" : "Вкл"}
                                </button>
                                <button class="accent-delete rounded-lg border border-zinc-700 px-2.5 py-1.5 text-xs" on:click={() => remove(plugin)} disabled={busy}>
                                    Удалить
                                </button>
                            </div>
                        </div>
                    {/each}
                </div>
            </section>
        {/each}
    {/if}

    <!-- Reserved slot for plugin-provided management widgets -->
    <section data-slot="plugin-slot" data-slot-name="plugins.extra" class="mt-8"></section>
</main>

<script lang="ts">
    import { onMount, onDestroy } from "svelte";
    import { open } from "@tauri-apps/api/dialog";
    import { invoke } from "@tauri-apps/api/tauri";
    import {
        installPlugg,
        listPlugins,
        togglePlugin,
        uninstallPlugg,
        activateEnabledPlugins,
        pluginErrors,
        pluginSettings,
    } from "../lib/pluginHost";

    let plugins: any[] = [];
    let busy = false;
    let errorMessage = "";
    let runtimeErrors: Record<string, string> = {};
    let settings: Record<string, (mount: HTMLElement) => (() => void) | void> = {};
    let settingsOpen: { node: HTMLElement; cleanup?: () => void } | null = null;

    pluginErrors.subscribe((value) => (runtimeErrors = value));
    pluginSettings.subscribe((value) => (settings = value));

    async function refresh() {
        try {
            plugins = await listPlugins();
        } catch (error) {
            errorMessage = `Не удалось загрузить список плагинов: ${
                error instanceof Error ? error.message : String(error)
            }`;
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
            await installPlugg(selected);
            await refresh();
        } catch (error) {
            errorMessage = `Не удалось установить плагин: ${
                error instanceof Error ? error.message : String(error)
            }`;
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
            await invoke("import_plugins_folder_command", { path: selected });
            await refresh();
            await activateEnabledPlugins();
        } catch (error) {
            errorMessage = `Не удалось импортировать папку: ${
                error instanceof Error ? error.message : String(error)
            }`;
        } finally {
            busy = false;
        }
    }

    async function setEnabled(plugin: any) {
        errorMessage = "";
        try {
            await togglePlugin(plugin.id, !plugin.enabled);
            await refresh();
            await activateEnabledPlugins();
        } catch (error) {
            errorMessage = `Не удалось изменить состояние плагина: ${
                error instanceof Error ? error.message : String(error)
            }`;
        }
    }

    async function remove(plugin: any) {
        errorMessage = "";
        try {
            await uninstallPlugg(plugin.id);
            await refresh();
        } catch (error) {
            errorMessage = `Не удалось удалить плагин: ${
                error instanceof Error ? error.message : String(error)
            }`;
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

    function openPluginSettings(plugin: any) {
        const render = settings[plugin.id];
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
            "background:#18181b;border:1px solid #3f3f46;border-radius:12px;padding:1.5rem;max-width:480px;width:100%;max-height:90vh;overflow-y:auto;position:relative;box-shadow:0 25px 50px -12px rgba(0,0,0,0.5);";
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
        const cleanup = render(panel);
        settingsOpen = { node, cleanup: typeof cleanup === "function" ? cleanup : undefined };
        node.appendChild(panel);
        document.body.appendChild(node);
    }

    function handleWindowKeydown(e: KeyboardEvent) {
        if (e.key === "Escape" && settingsOpen) closeSettings();
    }

    onMount(async () => {
        await refresh();
        await activateEnabledPlugins();
    });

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
            color: var(--accent-text);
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
        <button class="accent-btn rounded-lg px-4 py-2 font-semibold" on:click={installFile} disabled={busy}>
            Установить .plugg
        </button>
        <button class="rounded-lg border border-zinc-700 px-4 py-2" on:click={importFolder} disabled={busy}>
            Импортировать все из папки...
        </button>
    </div>

    {#if errorMessage}
        <div role="alert" class="mt-4 rounded-lg border border-red-700 bg-red-950/50 px-4 py-3 text-sm text-red-200">
            {errorMessage}
        </div>
    {/if}

    {#if plugins.length === 0}
        <p class="mt-8 text-zinc-400">Установленные плагины отсутствуют.</p>
    {:else}
        <div class="mt-6 divide-y divide-zinc-800 overflow-hidden rounded-xl border border-zinc-800 bg-zinc-900">
            {#each plugins as plugin (plugin.id)}
                <div class="flex items-center justify-between gap-4 px-4 py-3">
                    <div class="min-w-0">
                        <div class="font-semibold">{plugin.name}</div>
                        <div class="text-xs text-zinc-500">{plugin.id} · {plugin.version}</div>
                        {#if runtimeErrors[plugin.id]}
                            <p class="mt-1 rounded-lg border border-red-800 bg-red-950/40 px-3 py-1 text-xs text-red-300">
                                Ошибка: {runtimeErrors[plugin.id]}
                            </p>
                        {/if}
                    </div>
                    <div class="flex items-center gap-2">
                        {#if settings[plugin.id]}
                            <button type="button" on:click={() => openPluginSettings(plugin)} class="accent-link text-xs underline">
                                Настройки
                            </button>
                        {/if}
                        <button
                            class="rounded-lg border border-zinc-700 px-2.5 py-1.5 text-xs"
                            on:click={() => setEnabled(plugin)}
                        >
                            {plugin.enabled ? "Выкл" : "Вкл"}
                        </button>
                        <button class="accent-delete rounded-lg px-2.5 py-1.5 text-xs" on:click={() => remove(plugin)}>
                            Удалить
                        </button>
                    </div>
                </div>
            {/each}
        </div>
    {/if}

    <!-- Reserved slot for plugin-provided management widgets -->
    <section data-slot="plugin-slot" data-slot-name="plugins.extra" class="mt-8"></section>
</main>

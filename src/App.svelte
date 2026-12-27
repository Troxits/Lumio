<script lang="ts">
    import Router, { location } from "svelte-spa-router";
    import { onMount } from "svelte";
    import Home from "./routes/Home.svelte";
    import Player from "./routes/Player.svelte";
    import MyTab from "./lib/MyTab.svelte";
    import Plugins from "./routes/Plugins.svelte";
    import PluginCatalog from "./routes/PluginCatalog.svelte";
    import Library from "./routes/Library.svelte";
    import Profile from "./routes/Profile.svelte";
    import PluginPage from "./routes/PluginPage.svelte";
    import { activateEnabledPlugins, pluginPages, embeddedPluginUrls } from "./lib/pluginHost";
    import { errorText } from "./lib/media";

    const navigation = [
        { path: "/", label: "Каталог" },
        { path: "/my-tab", label: "Моя лента" },
        { path: "/library", label: "Библиотека" },
        { path: "/plugins", label: "Плагины" },
    ];
    const routes = {
        "/": Home,
        "/watch/:id/:index": Player,
        "/my-tab": MyTab,
        "/library": Library,
        "/profile": Profile,
        "/plugins": Plugins,
        "/plugins/catalog": PluginCatalog,
        "/plugin/:pluginId/:pageId": PluginPage,
        "*": PluginPage,
    };

    let startupError = "";
    let moreOpen = false;
    $: extraPages = $pluginPages;
    $: fullPortal = extraPages.some((page) => page.pluginId === "hentai-hub" &&
        $location === pluginPath(page) && Boolean(page.url || $embeddedPluginUrls[page.pluginId]));
    $: if (fullPortal) moreOpen = false;

    function pluginPath(page: { pluginId: string; id: string }): string {
        if (page.pluginId === "series-catalog" && page.id === "series-catalog-home") return "/?catalog=series-catalog";
        return "/plugin/" + encodeURIComponent(page.pluginId) + "/" + encodeURIComponent(page.id);
    }

    onMount(() => {
        activateEnabledPlugins().catch((error: unknown) => { startupError = errorText(error); });
    });
</script>

<svelte:window on:keydown={(event) => { if (event.key === "Escape") moreOpen = false; }} />

{#if !fullPortal}
<header class="border-b-2 lumio-surface-card">
    <nav aria-label="Основная навигация" class="mx-auto flex max-w-screen-xl flex-wrap items-center gap-2 px-4 py-3 sm:px-8">
        <span class="mr-3 font-bold">Lumio</span>
        {#each navigation as item (item.path)}
            <a href={"#" + item.path} aria-current={$location === item.path || (item.path === "/plugins" && $location === "/plugins/catalog") ? "page" : undefined}
                on:click={() => (moreOpen = false)}
                class="rounded-lg px-3 py-2 text-sm lumio-nav-button">
                {item.label}
            </a>
        {/each}
        {#if extraPages.length}
            <button type="button" class="rounded-lg px-3 py-2 text-sm lumio-nav-button"
                aria-expanded={moreOpen} aria-controls="plugin-nav" on:click={() => (moreOpen = !moreOpen)}>
                Ещё ▾
            </button>
        {/if}
        <a href="#/profile" aria-label="Профиль" title="Профиль" aria-current={$location === "/profile" ? "page" : undefined}
            on:click={() => (moreOpen = false)}
            class="ml-auto grid h-10 w-10 shrink-0 place-items-center rounded-lg lumio-nav-button">
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"
                stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <circle cx="12" cy="8" r="3.5" />
                <path d="M4.5 20c0-4.1 3.3-7 7.5-7s7.5 2.9 7.5 7" />
            </svg>
        </a>
    </nav>
    {#if extraPages.length}
        <nav id="plugin-nav" aria-label="Страницы плагинов" hidden={!moreOpen}
            class={moreOpen ? "mx-auto flex max-w-screen-xl flex-wrap items-center gap-2 border-2 rounded-xl px-4 py-3 sm:px-8 lumio-surface-card" : ""}>
            {#each extraPages as page (JSON.stringify([page.pluginId, page.id]))}
                <a href={"#" + pluginPath(page)} on:click={() => (moreOpen = false)}
                    aria-current={$location === pluginPath(page) ? "page" : undefined}
                    class="rounded-lg px-3 py-2 text-sm lumio-nav-button">
                    {page.title}
                </a>
            {/each}
        </nav>
    {/if}
</header>
{/if}

{#if startupError && !fullPortal}
    <p role="alert" class="whitespace-pre-line bg-red-950 px-4 py-3 text-red-200">
        Не удалось запустить плагины. {startupError}
        <button type="button" class="ml-2 underline" on:click={() => (startupError = "")}>Скрыть</button>
    </p>
{/if}

<Router routes={routes} />

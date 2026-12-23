<script lang="ts">
    import Router from "svelte-spa-router";
    import Home from "./routes/Home.svelte";
    import Player from "./routes/Player.svelte";
    import MyTab from "./lib/MyTab.svelte";
    import Plugins from "./routes/Plugins.svelte";
    import Library from "./routes/Library.svelte";
    import { activateEnabledPlugins } from "./lib/pluginHost";
    import { onMount, onDestroy } from "svelte";

    const routes = {
        "/": Home,
        "/watch/:id/:index": Player,
        "/my-tab": MyTab,
        "/library": Library,
        "/plugins": Plugins,
    };

    const missingPlugin = (event: Event) => {
        const role = (event as CustomEvent).detail?.role;
        if (role === "player") {
            window.alert("Ð”Ð»Ñ Ð¿Ñ€Ð¾ÑÐ¼Ð¾Ñ‚Ñ€Ð° ÑƒÑÑ‚Ð°Ð½Ð¾Ð²Ð¸Ñ‚Ðµ Ð¿Ð»Ð°Ð³Ð¸Ð½ Ð¿Ð»ÐµÐµÑ€Ð°.");
            window.location.hash = "#/plugins";
        }
    };

    onMount(() => {
        window.addEventListener("Lumio:missing-plugin", missingPlugin);
        activateEnabledPlugins().catch(() => {});
    });

    onDestroy(() => {
        window.removeEventListener("Lumio:missing-plugin", missingPlugin);
    });
</script>

<Router routes={routes} />


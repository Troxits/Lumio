<script lang="ts">
    import { pluginPages, pluginsLoading, embeddedPluginUrls } from "../lib/pluginHost";
    import EmbeddedPortal from "../lib/EmbeddedPortal.svelte";
    import { errorText } from "../lib/media";

    export let params: { pluginId?: string; pageId?: string } | null = null;
    let busy = false;
    let error = "";

    $: page = $pluginPages.find((item) => item.pluginId === params?.pluginId && item.id === params?.pageId);
    $: embeddedUrl = page?.url || (page ? $embeddedPluginUrls[page.pluginId] : undefined);
    $: if (params) {
        error = "";
    }

    function mountPage(node: HTMLElement, render: NonNullable<NonNullable<typeof page>["render"]>) {
        const cleanup = render(node);
        return { destroy: cleanup || (() => {}) };
    }

    async function openPage() {
        if (!page?.action || busy) return;
        busy = true;
        error = "";
        try {
            await page.action();
        } catch (reason) {
            error = errorText(reason);
        } finally {
            busy = false;
        }
    }
</script>

{#if page?.pluginId === "hentai-hub" && embeddedUrl}
    {#key page.pluginId + ":" + embeddedUrl}
        <EmbeddedPortal pluginId={page.pluginId} url={embeddedUrl} fullWindow />
    {/key}
{:else}
<main class={embeddedUrl ? "mx-auto max-w-screen-xl space-y-4 p-4 sm:px-8 sm:py-4" : "mx-auto max-w-3xl space-y-4 p-4 sm:p-8"}>
    {#if page}
        <h1 class="text-2xl font-bold">{page.title}</h1>
        {#if embeddedUrl}
            {#key page.pluginId + ":" + embeddedUrl}
                <EmbeddedPortal pluginId={page.pluginId} url={embeddedUrl} />
            {/key}
        {:else if page.render}
            {#key page.render}<div use:mountPage={page.render}></div>{/key}
        {:else}
        {#if page.badge}<p class="text-sm text-zinc-400">{page.badge}</p>{/if}
        <button type="button" class="rounded-lg bg-accent px-4 py-2 font-semibold hover:bg-accent_hover disabled:opacity-60"
            disabled={busy} on:click={openPage}>
            {busy ? "Открываем…" : "Открыть"}
        </button>
        {#if error}<p role="alert" class="text-red-200">Не удалось открыть страницу. {error}</p>{/if}
        {/if}
    {:else if $pluginsLoading}
        <p role="status" class="text-zinc-400">Загружаем плагины…</p>
    {:else}
        <h1 class="text-2xl font-bold">Страница недоступна</h1>
        <p class="text-zinc-400">Проверьте, включён ли плагин и доступна ли эта страница.</p>
        <a class="text-accent underline" href="#/plugins">К плагинам</a>
    {/if}
</main>
{/if}

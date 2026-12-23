<script lang="ts">
    // Clean home route - plugin slots for catalog, search, continue watching, etc.
    import { catalogProvider } from "../lib/pluginHost";
</script>

<div data-slot="plugin-slot" class="min-h-screen">
    {#if $catalogProvider}
        <!-- Header/Navigation slot -->
        <header data-slot="home-hero" class="mb-6"></header>

        <!-- Search slot -->
        <div data-slot="catalog-grid" class="mb-6"></div>

        <!-- Continue Watching slot -->
        <section data-slot="continue-watching" class="mb-8"></section>

        <!-- Trending/Ongoing slot -->
        <section data-slot="trending" class="mb-8"></section>

        <!-- Popular slot -->
        <section data-slot="popular" class="mb-8"></section>

        <!-- Genres/Categories slot -->
        <section data-slot="sidebar-extra" class="mb-8"></section>

        <!-- Footer slot -->
        <footer data-slot="footer" class="mt-12"></footer>
    {:else}
        <!-- Dev-Ð±Ñ€Ð°ÑƒÐ·ÐµÑ€ fallback: Ð¿Ð»Ð°Ð³Ð¸Ð½Ñ‹ Ð·Ð°Ð³Ñ€ÑƒÐ¶Ð°ÑŽÑ‚ÑÑ Ñ‚Ð¾Ð»ÑŒÐºÐ¾ Ñ‡ÐµÑ€ÐµÐ· Tauri -->
        <div class="min-h-screen flex flex-col items-center justify-center p-6 text-slate-300">
            <h1 class="text-2xl font-semibold mb-4">Lumio</h1>
            <p class="mb-8 max-w-md text-center leading-relaxed">
                ÐŸÐ»Ð°Ð³Ð¸Ð½Ñ‹ ÐºÐ°Ñ‚Ð°Ð»Ð¾Ð³Ð° Ð·Ð°Ð³Ñ€ÑƒÐ¶Ð°ÑŽÑ‚ÑÑ Ñ‚Ð¾Ð»ÑŒÐºÐ¾ Ð²Ð½ÑƒÑ‚Ñ€Ð¸ Ð¿Ñ€Ð¸Ð»Ð¾Ð¶ÐµÐ½Ð¸Ñ Tauri.<br />
                Ð’ Ð¾Ð±Ñ‹Ñ‡Ð½Ð¾Ð¼ Ð±Ñ€Ð°ÑƒÐ·ÐµÑ€Ðµ ({window.location.origin}) Tauri API Ð½ÐµÐ´Ð¾ÑÑ‚ÑƒÐ¿ÐµÐ½,<br />
                Ð¿Ð¾ÑÑ‚Ð¾Ð¼Ñƒ ÑÐ»Ð¾Ñ‚Ñ‹ ÐºÐ¾Ð½Ñ‚ÐµÐ½Ñ‚Ð° Ð¿ÑƒÑÑ‚Ñ‹Ðµ. Ð¡Ð¾Ð±ÐµÑ€Ð¸Ñ‚Ðµ Ð¿Ñ€Ð¸Ð»Ð¾Ð¶ÐµÐ½Ð¸Ðµ Ñ‡ÐµÑ€ÐµÐ·
                <code class="bg-slate-800 px-1.5 rounded">npm run tauri</code>, Ñ‡Ñ‚Ð¾Ð±Ñ‹ ÑƒÐ²Ð¸Ð´ÐµÑ‚ÑŒ ÐºÐ°Ñ‚Ð°Ð»Ð¾Ð³.
            </p>
            <a
                href="https://github.com/Troxits/Lumio/releases/latest"
                target="_blank"
                rel="noopener noreferrer"
                class="underline hover:text-white"
            >
                Ð¡ÐºÐ°Ñ‡Ð°Ñ‚ÑŒ Ñ€ÐµÐ»Ð¸Ð·
            </a>
        </div>
    {/if}
</div>

<style>
    /* Minimal styles - plugin will provide its own */
</style>



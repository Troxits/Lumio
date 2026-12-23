<script lang="ts">
    // Clean MyTab route - plugin slots for feed, library, weights, etc.
</script>

<div data-slot="plugin-slot" class="min-h-screen">
    <!-- Header slot -->
    <header data-slot="header" class="mb-6"></header>

    <!-- Tab navigation slot -->
    <nav data-slot="tabs" class="mb-6"></nav>

    <!-- Feed slot (smart recommendations) -->
    <section data-slot="feed" class="mb-8"></section>

    <!-- Library slot (user's collection) -->
    <section data-slot="library" class="mb-8"></section>

    <!-- Tag weights slot (taste calibration) -->
    <section data-slot="weights" class="mb-8"></section>

    <!-- Settings slot -->
    <section data-slot="settings" class="mb-8"></section>
</div>

<style>
    /* Minimal styles - plugin will provide its own */
</style>

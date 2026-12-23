<script lang="ts">
    // Clean library route - plugin slots for filters, grid, details, etc.
</script>

<div data-slot="plugin-slot" class="min-h-screen p-6">
    <!-- Header slot -->
    <header data-slot="library-header" class="mb-6"></header>

    <!-- Filters/Tabs slot -->
    <nav data-slot="library-tabs" class="mb-6"></nav>

    <!-- Library grid slot -->
    <section data-slot="library-grid" class="mb-8"></section>

    <!-- Footer/Import-Export slot -->
    <footer data-slot="library-footer" class="mt-12"></footer>
</div>

<style>
    /* Minimal styles - plugin will provide its own */
</style>

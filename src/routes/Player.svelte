<script lang="ts">
    export let params: { id: string; index: string };
</script>

<div data-slot="plugin-slot" class="min-h-screen" data-route-id={params.id} data-route-index={params.index}>
    <!-- Player slot - to be filled by plugin -->
    <div data-slot="player-overlay" class="aspect-video w-full rounded-xl bg-black"></div>

    <!-- Info slot - to be filled by plugin -->
    <div data-slot="info" class="mt-4"></div>

    <!-- Episodes/Seasons slot - to be filled by plugin -->
    <div data-slot="episodes" class="mt-4"></div>

    <!-- Related slot - to be filled by plugin -->
    <div data-slot="related" class="mt-4"></div>
</div>

<style>
    /* Minimal styles - plugin will provide its own */
</style>

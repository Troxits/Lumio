<script lang="ts">
    import { contentFilters, type ContentFilter } from "./media";

    export let value: ContentFilter = "all";
</script>

<div class="flex flex-wrap gap-2" role="group" aria-label="Тип контента">
    {#each contentFilters as filter (filter.id)}
        <button type="button" class="rounded-lg border border-zinc-700 px-3 py-2 text-sm aria-pressed:border-accent"
            aria-pressed={value === filter.id} on:click={() => (value = filter.id)}>
            {filter.label}
        </button>
    {/each}
</div>

<script lang="ts">
    export let category: string;
</script>

<span class="category-icon" data-category={category} aria-hidden="true">
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
        {#if category === "Каталоги"}
            <rect x="3.5" y="3.5" width="7" height="7" rx="1.3"/><rect x="13.5" y="3.5" width="7" height="7" rx="1.3"/>
            <rect x="3.5" y="13.5" width="7" height="7" rx="1.3"/><rect x="13.5" y="13.5" width="7" height="7" rx="1.3"/>
        {:else if category === "Плееры"}
            <rect x="3" y="4.5" width="18" height="15" rx="3"/><path d="m10 8.5 5.5 3.5-5.5 3.5z"/>
        {:else if category === "Темы"}
            <path d="M12 3.5a8.5 8.5 0 1 0 0 17c1.6 0 2.3-1 1.8-2.4-.5-1.3.2-2.3 1.7-2.3h1.7c2 0 3.3-1.6 3.3-3.7A8.5 8.5 0 0 0 12 3.5Z"/>
            <circle cx="7.5" cy="11.5" r=".7"/><circle cx="10" cy="7.5" r=".7"/><circle cx="15" cy="7.5" r=".7"/><circle cx="17.5" cy="11" r=".7"/>
        {:else if category === "Синхронизация"}
            <path d="M4.5 11a7.5 7.5 0 0 1 13-5.4L20 8M20 3.5V8h-4.5M19.5 13a7.5 7.5 0 0 1-13 5.4L4 16m0 4.5V16h4.5"/>
        {:else}
            <path d="M12 3v18M3 12h18M5.6 5.6l12.8 12.8M18.4 5.6 5.6 18.4"/><circle cx="12" cy="12" r="5"/>
        {/if}
    </svg>
</span>

<style>
    .category-icon {
        --category-color: #cbd5e1;
        display: grid;
        width: 3.25rem;
        height: 3.25rem;
        flex-shrink: 0;
        place-items: center;
        border-radius: .85rem;
        color: var(--category-color);
        background: color-mix(in srgb, var(--category-color) 12%, var(--lumio-card));
        border: 1px solid color-mix(in srgb, var(--category-color) 35%, var(--lumio-card));
    }
    .category-icon[data-category="Каталоги"] { --category-color: #7dd3fc; }
    .category-icon[data-category="Плееры"] { --category-color: #c4b5fd; }
    .category-icon[data-category="Темы"] { --category-color: #fde68a; }
    .category-icon[data-category="Синхронизация"] { --category-color: #86efac; }
    svg { width: 1.65rem; height: 1.65rem; }
</style>

<script lang="ts">
    import { onDestroy } from "svelte";
    import { skipProviders, type SkipContext, type SkipKind, type SkipMarker, type SkipProvider } from "./pluginHost";
    import { errorText } from "./media";

    export let context: SkipContext;
    export let position = 0;
    export let playing = false;
    export let seek: (seconds: number) => void;

    const kinds: { id: SkipKind; name: string }[] = [
        { id: "op", name: "Опенинг" }, { id: "ed", name: "Эндинг" }, { id: "recap", name: "Рекап" },
    ];
    let markers: SkipMarker[] = [];
    let draft: SkipMarker[] = [];
    let loading = false;
    let saving = false;
    let error = "";
    let request = 0;
    let lastKey = "";
    let lastProvider: SkipProvider | undefined;
    let skipped = new Set<string>();
    let autoSkip = false;
    try { autoSkip = localStorage.getItem("lumio:auto-skip") === "true"; } catch {}

    function valid(marker: SkipMarker, duration: number) {
        return kinds.some((kind) => kind.id === marker.kind) && Number.isFinite(marker.start) && Number.isFinite(marker.end)
            && marker.start >= 0 && marker.end > marker.start && marker.end <= duration;
    }

    function sync(provider: SkipProvider | undefined, target: SkipContext) {
        const key = JSON.stringify([target.item.id, target.media, target.season, target.episode, target.voice, Math.round(target.duration)]);
        if (key === lastKey && provider === lastProvider) return;
        lastKey = key; lastProvider = provider;
        const id = ++request;
        markers = []; draft = []; error = ""; skipped = new Set(); saving = false;
        loading = Boolean(provider && target.duration > 0);
        if (!provider || target.duration <= 0) return;
        void Promise.resolve().then(() => provider.getMarkers(target)).then((result) => {
            if (id !== request) return;
            markers = result.filter((marker) => valid(marker, target.duration)).sort((a, b) => a.start - b.start);
            draft = markers.map((marker) => ({ ...marker }));
        }).catch((reason) => { if (id === request) error = errorText(reason); })
            .finally(() => { if (id === request) loading = false; });
    }

    function setAuto(value: boolean) {
        autoSkip = value;
        try { localStorage.setItem("lumio:auto-skip", String(value)); } catch {}
    }

    function skip(marker: SkipMarker) {
        skipped.add(marker.kind + ":" + marker.start + ":" + marker.end);
        seek(marker.end);
    }
    function maybeSkip(marker: SkipMarker | undefined, enabled: boolean, active: boolean) {
        if (marker && enabled && active && !skipped.has(marker.kind + ":" + marker.start + ":" + marker.end)) skip(marker);
    }
    function add(kind: SkipKind) {
        if (draft.some((marker) => marker.kind === kind)) return;
        const start = Math.max(0, Math.min(position, context.duration - 1));
        draft = [...draft, { kind, start: Math.floor(start), end: Math.min(context.duration, Math.floor(start) + 60) }];
    }
    async function save(reset = false) {
        const provider = $skipProviders[0]?.provider;
        const target = context;
        const id = request;
        if (!provider || saving) return;
        if (!reset && draft.some((marker) => !valid(marker, target.duration))) {
            error = "Укажите корректные границы в секундах, в пределах длительности серии.";
            return;
        }
        saving = true; error = "";
        try {
            if (reset) await provider.resetMarkers(target);
            else await provider.saveMarkers(target, draft.map((marker) => ({ ...marker })));
            const result = await provider.getMarkers(target);
            if (id !== request) return;
            markers = result.filter((marker) => valid(marker, target.duration)).sort((a, b) => a.start - b.start);
            draft = markers.map((marker) => ({ ...marker }));
            skipped = new Set();
        } catch (reason) { if (id === request) error = errorText(reason); }
        finally { if (id === request) saving = false; }
    }

    $: sync($skipProviders[0]?.provider, context);
    $: current = markers.find((marker) => position >= marker.start && position < marker.end);
    $: maybeSkip(current, autoSkip, playing);
    onDestroy(() => { request++; });
</script>

{#if $skipProviders.length}
    <section class="space-y-2 rounded-xl border lumio-surface-card p-3" aria-label="Пропуск заставок">
        <div class="flex flex-wrap items-center gap-3 text-sm">
            <span class="font-semibold">Skip-маркеры</span>
            {#if current}<button type="button" class="rounded-lg bg-accent px-3 py-2 font-semibold" style:color="var(--accent-text)" on:click={() => { if (current) skip(current); }}>Пропустить · {kinds.find((kind) => kind.id === current?.kind)?.name}</button>{/if}
            <label class="flex items-center gap-2"><input type="checkbox" checked={autoSkip} on:change={(event) => setAuto(event.currentTarget.checked)} /> Автопропуск</label>
        </div>
        {#if loading}<p role="status" class="text-xs text-zinc-400">Ищем метки…</p>
        {:else if context.duration <= 0}<p class="text-xs text-zinc-400">Метки станут доступны после получения длительности видео.</p>
        {:else}
            <details>
                <summary class="cursor-pointer text-sm text-zinc-400">Настроить метки для текущей серии и озвучки</summary>
                <div class="mt-3 space-y-3">
                    {#each draft as marker, index (marker.kind)}
                        <div class="flex flex-wrap items-end gap-2 text-sm">
                            <span class="w-24 py-2">{kinds.find((kind) => kind.id === marker.kind)?.name}</span>
                            <label class="grid gap-1">Начало (сек)<input type="number" min="0" max={context.duration} step="0.1" class="w-28 rounded-lg border border-zinc-700 bg-zinc-900 p-2" bind:value={marker.start} /></label>
                            <label class="grid gap-1">Конец (сек)<input type="number" min="0" max={context.duration} step="0.1" class="w-28 rounded-lg border border-zinc-700 bg-zinc-900 p-2" bind:value={marker.end} /></label>
                            <button type="button" class="rounded-lg border border-zinc-700 px-3 py-2" on:click={() => draft = draft.filter((_, i) => i !== index)}>Удалить</button>
                        </div>
                    {/each}
                    <div class="flex flex-wrap gap-2 text-sm">
                        {#each kinds.filter((kind) => !draft.some((marker) => marker.kind === kind.id)) as kind}
                            <button type="button" class="rounded-lg border border-zinc-700 px-3 py-2" on:click={() => add(kind.id)}>+ {kind.name}</button>
                        {/each}
                        <button type="button" class="rounded-lg border border-zinc-700 px-3 py-2 hover:border-accent" disabled={saving} on:click={() => save()}>Сохранить</button>
                        <button type="button" class="rounded-lg border border-zinc-700 px-3 py-2 hover:border-accent" disabled={saving} on:click={() => save(true)}>Сбросить к AniSkip</button>
                    </div>
                </div>
            </details>
        {/if}
        {#if error}<p role="alert" class="text-xs text-red-200">{error}</p>{/if}
    </section>
{/if}

<script lang="ts">
    import { onMount } from "svelte";
    import { formatWatchTime, playbackHistory, type PlaybackRecord } from "../lib/playbackHistory";

    let records: PlaybackRecord[] = [];
    let loading = true;
    let sorting: "time" | "count" | "name" = "time";
    const types = [
        { id: "anime", title: "Аниме", color: "var(--accent)" },
        { id: "series", title: "Сериалы", color: "#67d4ce" },
        { id: "movie", title: "Фильмы", color: "#a99af1" },
        { id: "other", title: "Прочее", color: "#a1a1aa" },
    ] as const;

    function summarize(items: PlaybackRecord[]) {
        const titles = new Set(items.filter((item) => item.seconds > 0 || item.completed).map((item) => item.titleId));
        return { count: titles.size, seconds: items.reduce((sum, item) => sum + item.seconds, 0), completed: items.filter((item) => item.completed).length };
    }

    function genres(items: PlaybackRecord[], order: typeof sorting) {
        const groups = new Map<string, PlaybackRecord[]>();
        for (const item of items) {
            const tags = item.item.tags?.length ? item.item.tags : ["Без жанра"];
            for (const tag of new Set(tags.map((value) => value.trim().toLocaleLowerCase()).filter(Boolean))) {
                const group = groups.get(tag) || [];
                group.push(item);
                groups.set(tag, group);
            }
        }
        return [...groups].map(([name, group]) => ({ name: name.charAt(0).toUpperCase() + name.slice(1), ...summarize(group) }))
            .filter((group) => group.count > 0)
            .sort((a, b) => order === "name" ? a.name.localeCompare(b.name, "ru") : order === "count" ? b.count - a.count : b.seconds - a.seconds);
    }

    const genreColors = ["var(--accent)", "#a99af1", "#67d4ce", "#f0b76b", "#a1a1aa"];

    function ringBackground(items: { seconds: number; color: string }[]) {
        const total = items.reduce((sum, item) => sum + Math.max(0, item.seconds), 0);
        if (!total) return "var(--lumio-outline)";
        let position = 0;
        const segments = items.filter((item) => item.seconds > 0).map((item) => {
            const start = position;
            position += item.seconds / total * 100;
            return item.color + " " + start + "% " + Math.min(position, 100) + "%";
        });
        return "conic-gradient(" + segments.join(", ") + ")";
    }

    $: total = summarize(records);
    $: groups = types.map((type) => {
        const items = records.filter((record) => record.media === type.id);
        return { ...type, ...summarize(items), genres: genres(items, sorting) };
    });
    $: topGenres = genres(records, "time").filter((genre) => genre.seconds > 0).slice(0, 5);
    $: chartGroups = ["anime", "movie", "series", "other"]
        .map((id) => groups.find((group) => group.id === id))
        .filter((group): group is (typeof groups)[number] => Boolean(group && (group.id !== "other" || group.seconds > 0 || group.count > 0)));
    $: chartTotal = chartGroups.reduce((sum, group) => sum + group.seconds, 0);
    $: ring = ringBackground(chartGroups);

    onMount(() => {
        let active = true;
        void playbackHistory().then((items) => {
            if (active) { records = items; loading = false; }
        });
        return () => { active = false; };
    });
</script>

<main class="mx-auto max-w-5xl space-y-6 p-4 sm:p-8">
    <h1 class="text-2xl font-bold">Профиль</h1>
    <p class="text-sm text-zinc-400">Статистика фактического просмотра в Lumio.</p>
    {#if loading}<p role="status" class="text-zinc-400">Загружаем статистику…</p>
    {:else}
        <section class="grid grid-cols-1 gap-3 sm:grid-cols-3">
            <div class="rounded-xl border lumio-surface-card p-4"><p class="text-sm text-zinc-400">Всего тайтлов</p><p class="mt-1 text-2xl font-bold">{total.count}</p></div>
            <div class="rounded-xl border lumio-surface-card p-4"><p class="text-sm text-zinc-400">Время просмотра</p><p class="mt-1 text-2xl font-bold">{formatWatchTime(total.seconds)}</p></div>
            <div class="rounded-xl border lumio-surface-card p-4"><p class="text-sm text-zinc-400">Завершено серий / фильмов</p><p class="mt-1 text-2xl font-bold">{total.completed}</p></div>
        </section>
        <section class="grid gap-6 rounded-xl border lumio-surface-card p-5 sm:grid-cols-2 sm:gap-8" aria-label="Распределение просмотра">
            <div class="min-w-0 space-y-3">
                <h2 class="text-sm font-semibold text-zinc-300">Жанры</h2>
                {#if topGenres.length}
                    {#each topGenres as genre, index (genre.name)}
                        <div class="space-y-1.5">
                            <div class="flex flex-wrap items-baseline justify-between gap-2 text-sm">
                                <span class="font-medium">{genre.name}</span>
                                <span class="text-xs text-zinc-400">{formatWatchTime(genre.seconds)}</span>
                            </div>
                            <div class="h-1.5 overflow-hidden rounded-full bg-zinc-700"
                                role="progressbar" aria-label={genre.name + ", относительно самого просматриваемого жанра"}
                                aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(genre.seconds / topGenres[0].seconds * 100)}>
                                <div class="h-full rounded-full" style:background={genreColors[index]}
                                    style:width={genre.seconds / topGenres[0].seconds * 100 + "%"}></div>
                            </div>
                        </div>
                    {/each}
                {:else}
                    <p class="text-sm text-zinc-400">Жанры появятся после начала просмотра.</p>
                {/if}
            </div>
            <div class="min-w-0 space-y-3">
                <h2 class="text-sm font-semibold text-zinc-300">Типы контента</h2>
                <div class="flex flex-wrap items-center gap-5">
                    <div class="relative grid h-28 w-28 shrink-0 place-items-center rounded-full" style:background={ring}
                        role="img" aria-label={chartTotal ? "Распределение времени: " + chartGroups.map((group) => group.title + " " + Math.round(group.seconds / chartTotal * 100) + "%").join(", ") : "Пока нет времени просмотра"}>
                        <div class="grid h-[4.25rem] w-[4.25rem] place-items-center rounded-full text-center" style:background="var(--lumio-card)">
                            <span class="text-xs font-semibold">{chartTotal ? formatWatchTime(chartTotal) : "0 ч"}</span>
                        </div>
                    </div>
                    <ul class="min-w-0 flex-1 space-y-2 text-sm">
                        {#each chartGroups as group (group.id)}
                            <li class="flex items-center justify-between gap-2">
                                <span class="flex min-w-0 items-center gap-2"><span class="h-2.5 w-2.5 shrink-0 rounded-full" style:background={group.color} aria-hidden="true"></span>{group.title}</span>
                                <span class="shrink-0 text-xs tabular-nums text-zinc-400">{chartTotal ? Math.round(group.seconds / chartTotal * 100) : 0}%</span>
                            </li>
                        {/each}
                    </ul>
                </div>
                <p class="text-xs text-zinc-400">Доля фактического времени просмотра.</p>
            </div>
        </section>

        <label class="flex flex-wrap items-center gap-2 text-sm">
            Сортировка жанров
            <select class="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2" bind:value={sorting}>
                <option value="time">По времени</option><option value="count">По количеству</option><option value="name">По названию</option>
            </select>
        </label>
        {#each groups.filter((group) => group.id !== "other" || group.count) as group (group.id)}
            <details class="rounded-xl border lumio-surface-card p-4">
                <summary class="cursor-pointer font-semibold">
                    {group.title} <span class="ml-2 text-sm font-normal text-zinc-400">{group.count} тайтлов · {formatWatchTime(group.seconds)}</span>
                </summary>
                {#if group.genres.length}
                    <div class="mt-3 divide-y divide-zinc-700">
                        {#each group.genres as genre (genre.name)}
                            <div class="grid grid-cols-[1fr_auto] items-center gap-2 py-3">
                                <div><p class="font-medium">{genre.name}</p><p class="text-xs text-zinc-400">{genre.count} тайтлов</p></div>
                                <p class="text-sm">{formatWatchTime(genre.seconds)}</p>
                                <div class="col-span-2 h-1.5 overflow-hidden rounded-full bg-zinc-800">
                                    <div class="h-full rounded-full bg-accent" style:width={Math.min(100, group.seconds ? genre.seconds / group.seconds * 100 : 0) + "%"}></div>
                                </div>
                            </div>
                        {/each}
                    </div>
                {:else}
                    <p class="mt-3 text-sm text-zinc-400">Пока нет записанного времени просмотра.</p>
                {/if}
            </details>
        {/each}
        <p class="text-xs text-zinc-400">Один тайтл может относиться к нескольким жанрам. Его время учитывается в каждом из них.</p>
    {/if}
</main>

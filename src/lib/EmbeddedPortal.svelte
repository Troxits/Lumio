<script lang="ts">
    import { onMount } from "svelte";
    import { invoke } from "@tauri-apps/api/tauri";
    import { errorText } from "./media";

    export let pluginId: string;
    export let url: string;
    export let fullWindow = false;
    let region: HTMLElement;
    let loading = true;
    let native = false;
    let fallback = false;
    let error = "";
    let closed = false;
    let session = 0;
    function nextSession() { return crypto.getRandomValues(new Uint32Array(1))[0] || 1; }
    let frameId = 0;
    let previousBounds = "";
    let resizePending = false;
    let sending = false;
    let attemptId = 0;

    function bounded<T>(pending: Promise<T>, milliseconds: number, message: string): Promise<T> {
        return new Promise((resolve, reject) => {
            const timer = window.setTimeout(() => reject(new Error(message)), milliseconds);
            pending.then(
                (value) => { window.clearTimeout(timer); resolve(value); },
                (reason) => { window.clearTimeout(timer); reject(reason); },
            );
        });
    }

    function closeSession(id: number) {
        if (!id) return;
        // Backend marks the session cancelled before scheduling UI-thread destruction.
        void bounded(invoke("close_plugin_portal", { session: id }), 6000, "WebView2: истекло ожидание закрытия.")
            .catch((reason) => console.warn("Lumio portal close:", errorText(reason)));
    }

    function returnToLumio() {
        if (closed) return;
        attemptId++;
        const id = session;
        session = 0;
        native = false;
        closeSession(id);
        window.location.hash = "#/";
    }

    function handleReturnKey(event: KeyboardEvent) {
        if (fullWindow && (event.key === "Escape" || (event.altKey && event.key === "ArrowLeft"))) {
            event.preventDefault();
            returnToLumio();
        }
    }

    function start() { void open(); }

    function bounds() {
        const scale = window.devicePixelRatio || 1;
        if (document.visibilityState === "hidden") return { x: 0, y: 0, width: 0, height: 0 };
        if (fullWindow) return { x: 0, y: 0, width: Math.round(window.innerWidth * scale), height: Math.round(window.innerHeight * scale) };
        const rect = region.getBoundingClientRect();
        const header = document.querySelector("header")?.getBoundingClientRect();
        const left = Math.max(0, rect.left + 1);
        const top = Math.max(0, header?.bottom || 0, rect.top + 1);
        const right = Math.min(window.innerWidth, rect.right - 1);
        const bottom = Math.min(window.innerHeight, rect.bottom - 1);
        return { x: Math.round(left * scale), y: Math.round(top * scale),
            width: Math.round(Math.max(0, right - left) * scale), height: Math.round(Math.max(0, bottom - top) * scale) };
    }

    async function updateBounds() {
        if (!native || closed) return;
        resizePending = true;
        if (sending) return;
        sending = true;
        try {
            while (resizePending && native && !closed) {
                resizePending = false;
                const id = session;
                const current = bounds();
                const key = JSON.stringify(current);
                if (key === previousBounds) continue;
                await bounded(invoke("resize_plugin_portal", { session: id, bounds: current }), 6000,
                    "WebView2: истекло ожидание изменения размеров.");
                if (id === session) previousBounds = key;
            }
        } catch (reason) {
            if (!closed && native) {
                error = errorText(reason);
                native = false;
                closeSession(session);
            }
        }
        finally { sending = false; }
    }

    function schedule() {
        if (frameId || closed) return;
        frameId = requestAnimationFrame(() => { frameId = 0; void updateBounds(); });
    }

    async function open() {
        const generation = ++attemptId;
        loading = true;
        native = false;
        fallback = false;
        error = "";
        previousBounds = "";
        const previousSession = session;
        const id = session = nextSession();
        closeSession(previousSession);
        try {
            const current = bounds();
            if (current.width <= 0 || current.height <= 0) throw new Error("WebView2: область просмотра имеет нулевой размер.");
            const pending = invoke<boolean>("open_plugin_portal", { pluginId, url, session: id, bounds: current });
            // A response arriving after cancellation must never resurrect the portal.
            void pending.then(() => {
                if (closed || generation !== attemptId) closeSession(id);
            }, () => {});
            const embedded = await bounded(pending, 35000,
                "WebView2: команда открытия не ответила за 35 с.");
            if (closed || generation !== attemptId) { closeSession(id); return; }
            native = embedded;
            fallback = !embedded;
            if (native) schedule();
        } catch (reason) {
            if (!closed && generation === attemptId) {
                error = errorText(reason);
                native = false;
                // Invalidate even a command that arrives after the JS deadline.
                attemptId++;
                closeSession(id);
                loading = false;
            }
        } finally {
            if (!closed && generation === attemptId) loading = false;
        }
    }

    async function navigate(action: "back" | "forward" | "reload") {
        error = "";
        try { await bounded(invoke("navigate_plugin_portal", { session, action }), 6000, "WebView2: истекло ожидание навигации."); }
        catch (reason) { if (!closed) error = errorText(reason); }
    }

    onMount(() => {
        const previousOverflow = document.body.style.overflow;
        if (fullWindow) document.body.style.overflow = "hidden";
        const observer = new ResizeObserver(schedule);
        observer.observe(region);
        observer.observe(document.body);
        const header = document.querySelector("header");
        if (header && !fullWindow) observer.observe(header);
        window.addEventListener("resize", schedule);
        window.addEventListener("scroll", schedule, true);
        document.addEventListener("visibilitychange", schedule);
        void start();
        return () => {
            closed = true;
            attemptId++;
            if (fullWindow) document.body.style.overflow = previousOverflow;
            cancelAnimationFrame(frameId);
            observer.disconnect();
            window.removeEventListener("resize", schedule);
            window.removeEventListener("scroll", schedule, true);
            document.removeEventListener("visibilitychange", schedule);
            closeSession(session);
            session = 0;
        };
    });
</script>

<svelte:window on:keydown={handleReturnKey} />

<section class={fullWindow ? "fixed inset-0 z-[100] pointer-events-none" : "space-y-2"} aria-label="Встроенный просмотр">
    {#if fullWindow}
        <button type="button" class="pointer-events-auto absolute left-3 top-3 z-20 rounded-lg border px-3 py-2 text-sm font-semibold lumio-surface-card hover:border-accent"
            aria-label="Вернуться в Lumio" title="Вернуться в Lumio (Esc)" on:click={returnToLumio}>← В Lumio</button>
    {:else}
        <div class="flex flex-wrap items-center gap-2 text-sm">
            {#if native}
                <button type="button" class="rounded-lg border border-zinc-700 px-3 py-1.5 hover:border-accent" on:click={() => navigate("back")}>←</button>
                <button type="button" class="rounded-lg border border-zinc-700 px-3 py-1.5 hover:border-accent" on:click={() => navigate("forward")}>→</button>
                <button type="button" class="rounded-lg border border-zinc-700 px-3 py-1.5 hover:border-accent" on:click={() => navigate("reload")}>Обновить</button>
            {/if}
            <span class="text-zinc-400">{new URL(url).hostname}</span>
        </div>
    {/if}
    <div class={fullWindow ? "absolute inset-0 overflow-hidden" : "portal-region overflow-hidden rounded-xl border lumio-surface-card"} bind:this={region} aria-busy={loading}>
        {#if loading}
            {#if fullWindow}<p class="pointer-events-none absolute left-40 top-5 text-sm text-zinc-400" role="status">Подключение WebView2…</p>
            {:else}<p class="p-5 text-zinc-400" role="status">Открываем встроенный просмотр…</p>{/if}
        {:else if fallback}
            <iframe src={url} title="Встроенный контент плагина" class="pointer-events-auto h-full w-full border-0" sandbox="allow-scripts allow-same-origin allow-forms allow-presentation"
                allow="autoplay; fullscreen" allowfullscreen></iframe>
        {/if}
    </div>
    {#if error}
        <div role="alert" class={fullWindow ? "pointer-events-auto absolute left-1/2 top-1/2 z-20 w-11/12 max-w-lg -translate-x-1/2 -translate-y-1/2 rounded-xl border border-red-800 bg-red-950 p-4 text-red-200" : "rounded-xl border border-red-800 bg-red-950/50 p-3 text-red-200"}>
            Не удалось открыть встроенный просмотр. {error}
            <button type="button" class="ml-2 underline" disabled={loading} on:click={start}>Повторить</button>
        </div>
    {/if}
    {#if fallback && !fullWindow}<p class="text-xs text-zinc-400">На этой платформе доступность встроенного сайта зависит от его политики iframe.</p>{/if}
</section>

<style>
    .portal-region { height: max(360px, calc(100vh - 200px)); }
</style>

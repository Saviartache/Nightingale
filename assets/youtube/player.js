(() => {
    "use strict";
    const key = location.hash.slice(1);
    history.replaceState(null, "", "/");
    const status = document.getElementById("status");
    const original = document.getElementById("original");
    const pending = [];
    const lifetime = new AbortController();
    const disconnected = "Соединение с Nightingale завершено. Вкладку можно закрыть.";
    let player, poll, deadline;
    let generation = 0;
    let ready = false;
    let finished = false;
    let sending = false;
    let currentId;

    function finish(reason) {
        if (finished) return;
        finished = true;
        lifetime.abort();
        clearTimeout(poll);
        clearTimeout(deadline);
        status.textContent = reason;
        if (player) player.destroy();
        document.getElementById("stage").hidden = true;
    }

    function packet(event) {
        const ms = seconds => Number.isFinite(seconds) ? Math.max(0, Math.round(seconds * 1000)) : 0;
        return JSON.stringify({
            event, generation,
            position: ready ? ms(player.getCurrentTime()) : 0,
            duration: ready ? ms(player.getDuration()) : 0
        });
    }

    function request(path, body, signal, keepalive = false) {
        return fetch(path, {
            method: "POST",
            headers: { "Content-Type": "application/json", "X-Nightingale": key },
            body, signal, keepalive,
            credentials: "omit", redirect: "error", cache: "no-store",
        });
    }

    function post(event, keepalive = false) {
        return request("/sync", packet(event), AbortSignal.timeout(4500), keepalive);
    }

    async function watch() {
        const opening = setTimeout(() => lifetime.abort(), 4500);
        try {
            const response = await request("/watch", "{}", lifetime.signal);
            clearTimeout(opening);
            if (!response.ok || finished) return finish(disconnected);
            send("init");
            // EOF arrives independently of timer throttling in a background tab.
            await response.text();
            finish(disconnected);
        } catch {
            finish(disconnected);
        } finally {
            clearTimeout(opening);
        }
    }

    async function send(event) {
        if (finished) return;
        if (pending.length >= 16) return finish("Очередь команд переполнена");
        pending.push(event);
        if (sending) return;
        sending = true;
        clearTimeout(poll);
        try {
            while (pending.length && !finished) {
                const next = pending.shift();
                const response = await post(next);
                if (!response.ok) throw new Error();
                const state = await response.json();
                if (finished) return;
                if (state.generation !== generation) {
                    switchTrack(state);
                } else if (next === "error") {
                    finish("YouTube не разрешил воспроизведение. Откройте оригинал.");
                } else if (ready) {
                    for (const command of state.commands) apply(command);
                }
            }
        } catch {
            finish(disconnected);
        } finally {
            sending = false;
            if (!finished && ready) poll = setTimeout(() => send("position"), 800);
        }
    }

    function apply({ action, value }) {
        switch (action) {
            case "volume": player.setVolume(Math.round(value * 100)); break;
            case "seek": player.seekTo(value / 1000, true); break;
            case "play": player.playVideo(); break;
            case "pause": player.pauseVideo(); break;
            case "stop": player.stopVideo(); break;
        }
    }

    function report(event, message) {
        if (finished) return;
        status.textContent = message;
        send(event);
    }

    function onReady() {
        clearTimeout(deadline);
        ready = true;
        send("ready");
    }

    function onStateChange({ data }) {
        const state = YT.PlayerState;
        if (!ready && data === state.CUED) return onReady();
        if (!ready || finished) return;
        if (data === state.PLAYING) report("playing", "Воспроизведение");
        if (data === state.PAUSED) report("paused", "Пауза");
        if (data === state.ENDED) report("ended", "Трек завершён");
    }

    function switchTrack(state) {
        if (!/^[\w-]{11}$/.test(state.id)) throw new Error();
        pending.length = 0;
        ready = false;
        generation = state.generation;
        currentId = state.id;
        original.href = "https://music.youtube.com/watch?v=" + currentId;
        original.hidden = false;
        status.textContent = "Подключаем YouTube…";
        clearTimeout(deadline);
        deadline = setTimeout(() => send("error"), 20000);
        if (player) return player.cueVideoById(currentId);
        window.onYouTubeIframeAPIReady = () => {
            if (finished) return;
            player = new YT.Player("player", {
                videoId: currentId,
                playerVars: { origin: location.origin, controls: 1, playsinline: 1 },
                events: {
                    onReady, onStateChange,
                    onError: () => report("error", "Запись недоступна во встроенном плеере"),
                    onAutoplayBlocked: () => report("blocked", "Нажмите ▶ в плеере YouTube")
                }
            });
        };
        const script = document.createElement("script");
        script.src = "https://www.youtube.com/iframe_api";
        script.onerror = () => send("error");
        document.head.append(script);
    }

    window.addEventListener("pagehide", () => {
        if (finished) return;
        post("closed", true).catch(() => {});
        finish("Соединение завершено");
    });
    if (key) watch();
    else finish("Запустите трек из Nightingale");
})();

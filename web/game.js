import { savePlayer, withPlayer } from "./storage.js";

const byId = id => document.getElementById(id);
const canvas = document.querySelector("canvas");
const context = canvas.getContext("2d", { alpha: false });
const start = byId("start");
const exit = byId("exit");
const demo = byId("demo");
const status = byId("status");
const consoleButtons = [byId("select"), byId("reset")];
const keys = new Map([
    ["ArrowRight", 0], ["ArrowLeft", 1], ["ArrowUp", 2], ["ArrowDown", 3],
    ["Space", 4], ["KeyJ", 5], ["KeyG", 6], ["KeyY", 7], ["KeyH", 8], ["KeyF", 9],
    ["Enter", 11],
]);
const held = new Set();
let pulse = 0;
let showingDemo = false;
let quitting = false;
let running = false;

function controls() {
    let input = pulse;
    pulse = 0;
    for (const code of held) input |= 1 << keys.get(code);
    if (byId("color").checked) input |= 1 << 12;
    if (byId("left").checked) input |= 1 << 13;
    if (byId("right").checked) input |= 1 << 14;
    if (byId("picture").value === "crt") input |= 1 << 15;
    if (quitting) input |= 1 << 16;
    return input;
}

canvas.addEventListener("keydown", event => {
    if (event.altKey || event.metaKey || event.ctrlKey) return;
    if (showingDemo && (event.code === "Escape" || event.code === "Space")) {
        event.preventDefault();
        if (!event.repeat) pulse |= 1 << 18;
    } else if (keys.has(event.code)) {
        event.preventDefault();
        if (!event.repeat) held.add(event.code);
    } else if (event.code === "KeyD" && !event.repeat && !showingDemo) {
        pulse |= 1 << 17;
    }
});
window.addEventListener("keyup", event => held.delete(event.code));
canvas.addEventListener("blur", () => held.clear());
window.addEventListener("blur", () => held.clear());
consoleButtons.forEach((button, index) => button.onclick = () => {
    pulse |= 1 << (10 + index);
    canvas.focus();
});
demo.onclick = () => {
    pulse |= 1 << (showingDemo ? 18 : 17);
    canvas.focus();
};

function run(db, image, audio, gain) {
    return new Promise((resolve, reject) => {
        const worker = new Worker("./worker.js", { type: "module" });
        const mailbox = new SharedArrayBuffer(8);
        const reply = new Int32Array(mailbox);
        let nextPicture = 0;
        let nextAudio = 0;
        let pictureTimer;
        let pendingFrame;
        let retry;
        const sources = new Set();

        function clearAudio() {
            for (const source of sources) source.stop();
            sources.clear();
            nextAudio = 0;
        }

        function respond() {
            Atomics.store(reply, 1, controls());
            Atomics.store(reply, 0, 1);
            Atomics.notify(reply, 0);
        }

        function paint({ kind, bytes, samples }) {
            if (!quitting) {
                if (bytes.length) {
                    const width = kind === 2 ? 640 : 160;
                    const height = kind === 2 ? 388 : 194;
                    if (canvas.width !== width || canvas.height !== height) {
                        canvas.width = width;
                        canvas.height = height;
                    }
                    context.putImageData(new ImageData(new Uint8ClampedArray(bytes.buffer), width, height), 0, 0);
                }
                if (samples.length && audio.state === "running") {
                    const source = audio.createBufferSource();
                    source.buffer = audio.createBuffer(1, samples.length, audio.sampleRate);
                    source.buffer.copyToChannel(samples, 0);
                    source.connect(gain);
                    sources.add(source);
                    source.onended = () => sources.delete(source);
                    if (nextAudio < audio.currentTime) nextAudio = audio.currentTime + 0.03;
                    source.start(nextAudio);
                    nextAudio += samples.length / audio.sampleRate;
                }
            }
            respond();
        }

        // Keep only one presentation outstanding. Hidden time and long stalls
        // do not accumulate gameplay ticks or an audio backlog.
        function pace() {
            clearTimeout(pictureTimer);
            if (!pendingFrame || document.hidden && !quitting) return;
            const now = performance.now();
            if (nextPicture < now - 250) {
                nextPicture = now;
                clearAudio();
            }
            pictureTimer = setTimeout(() => {
                const frame = pendingFrame;
                pendingFrame = undefined;
                nextPicture = Math.max(nextPicture + 1000 / 60, performance.now() - 1000 / 60);
                paint(frame);
            }, quitting ? 0 : Math.max(0, nextPicture - now));
        }

        function visibility() {
            held.clear();
            pulse = 0;
            nextPicture = 0;
            clearAudio();
            pace();
        }

        function finish(error) {
            clearTimeout(pictureTimer);
            clearAudio();
            document.removeEventListener("visibilitychange", visibility);
            worker.terminate();
            if (error) reject(error);
            else resolve();
        }

        async function persist(bytes) {
            clearAudio();
            exit.disabled = true;
            try {
                await savePlayer(db, bytes);
                retry = undefined;
                exit.textContent = "Save and exit";
                exit.disabled = quitting;
                status.textContent = "Player data saved";
                nextPicture = 0;
                respond();
            } catch (error) {
                retry = bytes;
                exit.textContent = "Retry save";
                exit.disabled = false;
                status.textContent = `Save failed. ${error.message}`;
            }
        }

        exit.onclick = () => {
            if (retry) {
                void persist(retry);
                return;
            }
            quitting = true;
            exit.disabled = true;
            clearAudio();
            pace();
        };
        document.addEventListener("visibilitychange", visibility);
        worker.onerror = event => finish(new Error(event.message));
        worker.onmessage = ({ data }) => {
            if (data.error) return finish(new Error(data.error));
            if (data.done) return finish();
            if (data.notice) status.textContent = data.notice;
            if ("demo" in data) {
                showingDemo = data.demo;
                demo.textContent = showingDemo ? "Leave demo" : "Play demo";
                clearAudio();
            }
            if (data.kind === 0) respond();
            if (data.kind === 3) void persist(data.bytes);
            if (data.kind === 1 || data.kind === 2) {
                pendingFrame = data;
                pace();
            }
        };
        worker.postMessage({ mailbox, image, rate: audio.sampleRate });
    });
}

start.onclick = async () => {
    if (running) return;
    if (!crossOriginIsolated) {
        status.textContent = "Adventure needs a server configured for cross-origin isolation.";
        return;
    }
    running = true;
    quitting = false;
    start.disabled = true;
    status.textContent = "Opening player data";
    let audio;
    try {
        audio = new AudioContext();
        const gain = audio.createGain();
        gain.connect(audio.destination);
        const mute = () => { gain.gain.value = byId("mute").checked ? 0 : 1; };
        byId("mute").onchange = mute;
        mute();
        await audio.resume();
        await withPlayer(async (db, image) => {
            for (const control of [...consoleButtons, demo, exit]) control.disabled = false;
            canvas.focus();
            status.textContent = "";
            await run(db, image, audio, gain);
        });
        status.textContent = "Session closed";
    } catch (error) {
        status.textContent = error.message;
    } finally {
        if (audio) await audio.close();
        byId("mute").onchange = null;
        for (const control of [...consoleButtons, demo, exit]) control.disabled = true;
        start.disabled = false;
        running = false;
        showingDemo = false;
        demo.textContent = "Play demo";
        exit.textContent = "Save and exit";
        held.clear();
        pulse = 0;
    }
};

import init, { play } from "./wasm/adventure.js";

self.onmessage = async ({ data: { mailbox, image, rate } }) => {
    const reply = new Int32Array(mailbox);
    // Block only the worker. Acknowledgments wake the exact Rust host call,
    // including a presentation nested inside console-switch processing.
    globalThis.adventureHost = {
        exchange(kind, pixels, pcm) {
            Atomics.store(reply, 0, 0);
            const bytes = pixels.slice();
            const samples = pcm.slice();
            self.postMessage({ kind, bytes, samples }, [bytes.buffer, samples.buffer]);
            Atomics.wait(reply, 0, 0);
            return Atomics.load(reply, 1);
        },
        demo(active) { self.postMessage({ demo: active }); },
        notice(text) { self.postMessage({ notice: text }); },
    };
    try {
        await init();
        play(image, rate);
        self.postMessage({ done: true });
    } catch (error) {
        self.postMessage({ error: error.message });
    }
};

Adventure
=========

Build and play:

    make
    make run

The executable is `target/release/adventure`, based on the frame-oriented Rust game in `src/`. The independent Python port remains in `py/`; run it with `make -C py run`. The default CRT renderer uses the local `../crt` crate (`~/crt`). Rust builds require SDL2 development files, pkg-config, and Rust with rustfmt and Clippy. The cartridge and assembly analysis tools remain in `rom/`.


Record, replay, and validate
---------------------------

Normal interactive play saves completed wins in `$XDG_DATA_HOME/adventure/player.sqlite3` (default `~/.local/share/adventure/player.sqlite3`). Recording starts when Reset launches the selected game. A win records through its victory sequence, or through an earlier Select, Reset, or quit. Each new game can produce a separate recording.

Press D for a random saved win. Demos also start at the original idle palette transition when a saved win is available. Escape or Space returns to the suspended game. Color/B&W, renderer, mute, and sizing use the current window settings during demos. Saved game versions, difficulty settings, and gameplay inputs drive the replay.

The file commands below support standalone recordings and cartridge validation. They and bounded runs operate independently of the player database.

| Command                         | Behavior                                                  |
|---------------------------------|-----------------------------------------------------------|
| `adventure`                     | Interactive play with display and sound                    |
| `adventure --record FILE`       | Record consumed gameplay inputs                           |
| `adventure --replay FILE`       | Play an input recording with display and sound             |
| `adventure --trace FILE`        | Record a trace and validate live against the cartridge     |
| `adventure --verify FILE`       | Validate a trace against both implementations, headlessly  |
| `adventure --validate`          | Validate interactive play without saving a trace           |

Add `--headless` for silent, full speed execution without SDL, or `--display` for display, sound, and normal pacing. Both switches work with input replay and trace verification. For example:

    make run ARGS='--record play.input'
    make run ARGS='--replay play.input --headless'
    make run ARGS='--trace play.trace'
    make validate TRACE=play.trace
    make run ARGS='--verify play.trace --display'

Every trace workflow runs the main game and an independent original-instruction emulator together. At each frame boundary the raw emulator catches up before the single pacing sleep. Input playback runs only the main game. `--record` can accompany `--trace` or `--validate`, using separate output paths. Recording replaces its output file and finishes on normal quit.

`--renderer crt` (default) uses retained NTSC/CRT rendering; `--renderer simple` uses the original palette renderer. Press C to toggle while playing or replaying. The window starts at 5x (1600×970); number-row 1–5 restores the corresponding size.

Native presentation automatically uses the sibling `crt/native` GPU backend when supported and falls back to the regular CPU pipeline when unavailable. Use `CRT_BACKEND=cpu make run` to force CPU rendering or `CRT_BACKEND=gpu make run` to require a hardware GPU. Both modes preserve the host's frame pacing. `make smoke` also works with either override; GPU snapshots read back only when requested.

`--frames N` bounds live play; it is required for headless live runs. `--unpaced` removes display pacing. `--snapshot FILE.bmp` saves the final displayed picture. Displayed audio uses continuous synthesis. `adventure --help` lists options and controls.


Controls
--------

| Action                | Keys                              |
|-----------------------|-----------------------------------|
| Move                  | Arrow keys; keypad 8/2/4/6         |
| Fire / drop           | Space; Left Ctrl; keypad 5         |
| Select game           | F1; Tab                           |
| Reset / start         | F2; Enter; keypad Enter            |
| Color / monochrome    | F3 / F4                           |
| Left difficulty A / B | F5 / F6                           |
| Right difficulty A/B  | F7 / F8                           |
| Mute                  | M                                 |
| Window size 1x–5x     | Number-row 1 / 2 / 3 / 4 / 5       |
| CRT/simple renderer  | C                                  |
| Demo / return         | D to start; Escape or Space to return |
| Quit                  | Escape in live play; Ctrl+Q; Cmd+Q |

Displayed modes start unmuted at 960×582 with both difficulty switches at B. Mute, resizing, and quit remain live during replay and verification. Early quit ends playback without reporting complete verification. The right joystick uses Y/H/G/J and F; its directions affect inactivity.


Development
-----------

    make lint
    make test
    make smoke
    make -C py test

`make check` also verifies ROM reconstruction; it requires GNU Make 4.3+, a C compiler, curl, tar, sha256sum, Python, and uv. ROM builds select `gmake` when installed; `ROM_MAKE` and `DASM` provide overrides. Cargo uses one workspace lockfile and shared `target/` directory. `make mostlyclean` preserves the release executable; `make clean` removes build assets too.

The game library can run without SDL or the cartridge emulator by disabling the default `sdl` and `validation` Cargo features. Hosts implement `runtime::FrameHost`; optional recording and validation belong to `Adventure::session`. Check this portable configuration with `make lint CARGO_FEATURES=--no-default-features` and `make test TEST_PACKAGES='-p adventure' CARGO_FEATURES=--no-default-features`.

[NOTES.md](NOTES.md) contains the consolidated gameplay, rendering, audio, recording, validation, Python, and ROM workflows. [tests/README.md](tests/README.md) describes retained fixtures and performance tools.


Browser
-------

Run `make serve-web` and open `http://127.0.0.1:8765`. The build uses the Rust `wasm32-unknown-unknown` target, wasm-bindgen CLI 0.2.129, rsync, and Python 3. Use `WEB_PORT` to change the local port. Static deployment of `target/web` requires cross-origin isolation headers as documented in NOTES.md.

Start enables play and audio. The Picture menu switches between CRT and simple output. Winning attempts autosave to browser storage and provide demos. Use Save and exit to close the session and finish any pending save.

//! The worker waits at each host boundary, preserving the Rust scheduler stack.

use std::num::NonZeroU32;

use crt::{OutputBufferMut, PixelFormat, RasterLayout, RenderStamp, Renderer, ViewConfig};
use wasm_bindgen::prelude::*;

use crate::adventure::Adventure;
use crate::crt_source::{self, CrtSource};
use crate::input::{Controls, Difficulty, Direction, Joystick};
use crate::palette::rgb_color;
use crate::player::{self, PlayerHost};
use crate::player_store::PlayerStore;
use crate::runtime::FrameHost;
use crate::sound::{PictureSynthesizer, Sound};
use crate::video::{Frame, FrameStamp, HEIGHT, WIDTH};

#[wasm_bindgen(inline_js = "
export const now = Date.now;
export const exchange = (kind, pixels, pcm) => globalThis.adventureHost.exchange(kind, pixels, pcm);
export const demo = active => globalThis.adventureHost.demo(active);
export const notice = message => globalThis.adventureHost.notice(message);
")]
extern "C" {
    pub(crate) fn now() -> f64;
    fn exchange(kind: u32, pixels: &[u8], pcm: &[f32]) -> u32;
    fn demo(active: bool);
    fn notice(message: &str);
}

const CRT_WIDTH: usize = WIDTH * 4;
const CRT_HEIGHT: usize = HEIGHT * 2;

struct PictureOutput {
    source: CrtSource,
    renderer: Renderer,
    crt: Vec<u8>,
    crt_stamp: Option<RenderStamp>,
    simple: Vec<u8>,
    simple_stamp: Option<FrameStamp>,
    previous_mode: Option<bool>,
}

impl PictureOutput {
    fn new() -> Result<Self, String> {
        let config = crt_source::config();
        let raster = RasterLayout::atari2600(HEIGHT as u32);
        let mut renderer = Renderer::new_composite(config, raster).map_err(|e| e.to_string())?;
        let mut view = ViewConfig::new(CRT_WIDTH as u32, CRT_HEIGHT as u32, raster);
        view.reference_aspect = (WIDTH * 2) as f32 / HEIGHT as f32;
        renderer.set_view(view).map_err(|e| e.to_string())?;
        Ok(Self {
            source: CrtSource::new(config)?,
            renderer,
            crt: vec![0; CRT_WIDTH * CRT_HEIGHT * 4],
            crt_stamp: None,
            simple: vec![0; WIDTH * HEIGHT * 4],
            simple_stamp: None,
            previous_mode: None,
        })
    }

    // Each mode retains its own picture and damage cursor across switches.
    fn render(&mut self, frame: &Frame, crt: bool) -> Result<&[u8], String> {
        let switched = self.previous_mode != Some(crt);
        self.previous_mode = Some(crt);
        if crt {
            let changed = self.source.update(frame, |row, line, region| {
                self.renderer
                    .submit_line_region(row, line, region)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            })?;
            if !changed && !switched {
                return Ok(&[]);
            }
            let output = OutputBufferMut::new(
                &mut self.crt,
                CRT_WIDTH as u32,
                CRT_HEIGHT as u32,
                CRT_WIDTH * 4,
                PixelFormat::Rgba8,
            )
            .map_err(|e| e.to_string())?;
            let report = self
                .renderer
                .render_into(output, self.crt_stamp)
                .map_err(|e| e.to_string())?;
            self.crt_stamp = Some(report.stamp);
            return Ok(if switched || !report.changed.is_empty() {
                &self.crt
            } else {
                &[]
            });
        }

        let mut changed = switched;
        for (row, range) in frame
            .damage_since(self.simple_stamp)
            .into_iter()
            .enumerate()
        {
            if let Some(range) = range {
                for x in range {
                    let index = row * WIDTH + x;
                    let [r, g, b] = rgb_color(frame.pixels()[index]);
                    self.simple[index * 4..][..4].copy_from_slice(&[r, g, b, 255]);
                }
                changed = true;
            }
        }
        self.simple_stamp = Some(frame.stamp());
        Ok(if changed { &self.simple } else { &[] })
    }
}

struct BrowserHost {
    output: PictureOutput,
    live: PictureSynthesizer,
    demo: Option<PictureSynthesizer>,
    sample_rate: NonZeroU32,
    input: u32,
    demo_request: bool,
    demo_exit: bool,
}

impl BrowserHost {
    fn accept(&mut self, input: u32) -> Option<Controls> {
        self.input = input;
        self.demo_request |= input & (1 << 17) != 0;
        self.demo_exit |= input & (1 << 18) != 0;
        if input & (1 << 16) != 0 {
            return None;
        }

        let bit = |n: u32| input & (1 << n) != 0;
        let joystick = |base| Joystick {
            direction: Direction {
                right: bit(base),
                left: bit(base + 1),
                up: bit(base + 2),
                down: bit(base + 3),
            },
            fire: bit(base + 4),
        };
        let difficulty = |n| if bit(n) { Difficulty::A } else { Difficulty::B };
        Some(Controls {
            left: joystick(0),
            right: joystick(5),
            select: bit(10),
            reset: bit(11),
            color: bit(12),
            left_difficulty: difficulty(13),
            right_difficulty: difficulty(14),
        })
    }
}

impl FrameHost for BrowserHost {
    fn sample_controls(&mut self) -> Result<Option<Controls>, String> {
        let input = exchange(0, &[], &[]);
        Ok(self.accept(input))
    }

    fn present(&mut self, frame: &Frame, sound: &Sound) -> Result<Option<Controls>, String> {
        let crt = self.input & (1 << 15) != 0;
        let pixels = self.output.render(frame, crt)?;
        let synth = self.demo.as_mut().unwrap_or(&mut self.live);
        let input = exchange(if crt { 2 } else { 1 }, pixels, synth.render(sound));
        Ok(self.accept(input))
    }
}

impl PlayerHost for BrowserHost {
    fn set_demo_active(&mut self, active: bool) -> Result<(), String> {
        self.demo = active.then(|| PictureSynthesizer::new(self.sample_rate));
        demo(active);
        Ok(())
    }
    fn take_demo_request(&mut self) -> bool {
        std::mem::take(&mut self.demo_request)
    }
    fn take_demo_exit(&mut self) -> bool {
        std::mem::take(&mut self.demo_exit)
    }
    fn tv_color(&self) -> bool {
        self.input & (1 << 12) != 0
    }
    fn no_saved_wins(&mut self) {
        notice("No saved wins for demo playback");
    }
    fn saved(&mut self, store: &PlayerStore) -> Result<(), String> {
        exchange(3, &store.image()?, &[]);
        Ok(())
    }
}

#[wasm_bindgen]
pub fn play(image: Option<Vec<u8>>, rate: u32) -> Result<(), JsError> {
    run(image, rate).map_err(|error| JsError::new(&error))
}

fn run(image: Option<Vec<u8>>, rate: u32) -> Result<(), String> {
    let sample_rate = NonZeroU32::new(rate).ok_or("invalid audio sample rate")?;
    let store = PlayerStore::from_image(image.as_deref())?;
    let mut host = BrowserHost {
        output: PictureOutput::new()?,
        live: PictureSynthesizer::new(sample_rate),
        demo: None,
        sample_rate,
        input: 0,
        demo_request: false,
        demo_exit: false,
    };
    if image.is_none() {
        host.saved(&store)?;
    }
    player::run(&mut Adventure::default(), &mut host, store)?;
    Ok(())
}

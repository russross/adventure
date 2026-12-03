//! Encode stamped Atari picture damage for either CRT presenter.

use crate::video::{Frame, FrameStamp, WIDTH};
use crt::source::atari2600::{AtariEncoder, AtariLine, AtariProfile, TiaColor};
use crt::{CompositeConfig, CompositeLine, ConnectionProfile, SignalLineBuffer};
use std::ops::Range;

pub(crate) fn config() -> CompositeConfig {
    let mut config = CompositeConfig::default();
    config.receiver.connection = ConnectionProfile::CleanRf;
    config
}

pub(crate) struct CrtSource {
    encoder: AtariEncoder,
    signal: SignalLineBuffer,
    stamp: Option<FrameStamp>,
}

impl CrtSource {
    pub(crate) fn new(config: CompositeConfig) -> Result<Self, String> {
        Ok(Self {
            encoder: AtariEncoder::new(AtariProfile::default(), config.sampling)
                .map_err(|e| e.to_string())?,
            signal: SignalLineBuffer::new(),
            stamp: None,
        })
    }

    pub(crate) fn update(
        &mut self,
        frame: &Frame,
        mut submit: impl FnMut(u32, CompositeLine<'_>, Range<usize>) -> Result<(), String>,
    ) -> Result<bool, String> {
        let mut changed = false;
        // Each presenter owns a source stamp. Missing several changes is safe:
        // the frame widens those rows before source encoding and filter expansion.
        for (row, span) in frame.damage_since(self.stamp).into_iter().enumerate() {
            let Some(span) = span else { continue };
            let pixels = &frame.pixels()[row * WIDTH..(row + 1) * WIDTH];
            let colors = std::array::from_fn(|x| TiaColor::from_register(pixels[x]));
            let samples = self
                .encoder
                .encode_line_region(&AtariLine::new(&colors), span, &mut self.signal)
                .map_err(|e| e.to_string())?;
            submit(
                row as u32,
                self.signal.as_line().map_err(|e| e.to_string())?,
                samples,
            )?;
            changed = true;
        }
        self.stamp = Some(frame.stamp());
        Ok(changed)
    }
}

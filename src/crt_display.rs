//! Retained Atari signals presented directly by the native GPU or CPU backend.
use crate::crt_source::{self, CrtSource};
use crate::video::{Frame, HEIGHT, WIDTH};
use crt::{RasterLayout, Renderer, ViewConfig};
use crt_native::Display;
use sdl2::pixels::PixelFormatEnum;
use sdl2::surface::Surface;
use std::path::Path;

pub(crate) struct CrtDisplay {
    renderer: Renderer,
    source: CrtSource,
    size: (u32, u32),
}
impl CrtDisplay {
    pub(crate) fn new() -> Result<Self, String> {
        let config = crt_source::config();
        Ok(Self {
            renderer: Renderer::new_composite(config, RasterLayout::atari2600(HEIGHT as u32))
                .map_err(|e| e.to_string())?,
            source: CrtSource::new(config)?,
            size: (0, 0),
        })
    }
    pub(crate) fn resize(&mut self, display: &Display) -> Result<bool, String> {
        let size = display.size();
        if size.0 == 0 || size.1 == 0 {
            return Ok(false);
        }
        let changed = size != self.size;
        if changed {
            let mut view = ViewConfig::new(size.0, size.1, self.renderer.raster());
            view.reference_aspect = (WIDTH * 2) as f32 / HEIGHT as f32;
            self.renderer.set_view(view).map_err(|e| e.to_string())?;
            self.size = size;
        }
        Ok(changed)
    }
    pub(crate) fn update(&mut self, display: &Display, frame: &Frame) -> Result<bool, String> {
        let size = display.size();
        if size.0 == 0 || size.1 == 0 {
            return Ok(false);
        }
        let mut changed = self.resize(display)?;
        changed |= self.source.update(frame, |row, line, samples| {
            display
                .submit_line_region(&mut self.renderer, row, line, samples)
                .map(|_| ())
                .map_err(|e| e.to_string())
        })?;
        Ok(changed)
    }
    pub(crate) fn draw(&mut self, display: &mut Display, force: bool) -> Result<(), String> {
        display.present_crt(&mut self.renderer, force)
    }
    pub(crate) fn snapshot(&mut self, display: &mut Display) -> Result<Vec<u8>, String> {
        display.snapshot(&mut self.renderer)
    }
    pub(crate) fn save_snapshot(
        &mut self,
        display: &mut Display,
        path: &Path,
    ) -> Result<(), String> {
        let mut bytes = self.snapshot(display)?;
        let view = self.renderer.view();
        let surface = Surface::from_data(
            &mut bytes,
            view.width,
            view.height,
            view.width * 4,
            PixelFormatEnum::RGBA32,
        )?;
        surface
            .convert_format(PixelFormatEnum::RGB24)?
            .save_bmp(path)
    }
}

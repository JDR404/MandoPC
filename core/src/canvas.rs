//! Reconstruye la imagen del PC en el movil aplicando los rectangulos recibidos.

use anyhow::{bail, Context, Result};
use zune_core::bytestream::ZCursor;
use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;
use zune_jpeg::JpegDecoder;

use crate::frame::Frame;

#[derive(Default)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    /// Pixeles RGBA, fila a fila.
    pub pixels: Vec<u8>,
}

impl Canvas {
    pub fn apply(&mut self, data: &[u8]) -> Result<()> {
        let frame = Frame::parse(data).context("fotograma dañado")?;
        let (width, height) = (frame.width as u32, frame.height as u32);
        if (width, height) != (self.width, self.height) {
            if !frame.full {
                bail!("faltaba la imagen completa");
            }
            self.width = width;
            self.height = height;
            self.pixels = vec![0; width as usize * height as usize * 4];
        }
        for tile in &frame.tiles {
            let options = DecoderOptions::default()
                .set_max_width(frame.width as usize)
                .set_max_height(frame.height as usize)
                .jpeg_set_out_colorspace(ColorSpace::RGBA);
            let mut decoder = JpegDecoder::new_with_options(ZCursor::new(tile.jpeg), options);
            let pixels = decoder.decode().map_err(|e| anyhow::anyhow!("JPEG: {e:?}"))?;
            let row = tile.w as usize * 4;
            if decoder.dimensions() != Some((tile.w as usize, tile.h as usize))
                || pixels.len() != row * tile.h as usize
            {
                bail!("tamaño de bloque inesperado");
            }
            for (index, source) in pixels.chunks_exact(row).enumerate() {
                let at = ((tile.y as usize + index) * width as usize + tile.x as usize) * 4;
                self.pixels[at..at + row].copy_from_slice(source);
            }
        }
        Ok(())
    }
}

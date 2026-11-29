//! Fotograma binario: solo los rectangulos de la pantalla que cambiaron, en JPEG.

const MAGIC: u8 = 1;
const HEADER: usize = 8;
const TILE_HEADER: usize = 12;

#[derive(Debug, PartialEq)]
pub struct Tile<'a> {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
    pub jpeg: &'a [u8],
}

pub struct FrameWriter {
    data: Vec<u8>,
    count: u16,
}

impl FrameWriter {
    /// `full` indica que los rectangulos cubren toda la imagen.
    pub fn new(width: u16, height: u16, full: bool) -> Self {
        let mut data = vec![MAGIC, full as u8];
        data.extend_from_slice(&width.to_le_bytes());
        data.extend_from_slice(&height.to_le_bytes());
        data.extend_from_slice(&[0, 0]);
        FrameWriter { data, count: 0 }
    }

    pub fn push(&mut self, x: u16, y: u16, w: u16, h: u16, jpeg: &[u8]) {
        for value in [x, y, w, h] {
            self.data.extend_from_slice(&value.to_le_bytes());
        }
        self.data.extend_from_slice(&(jpeg.len() as u32).to_le_bytes());
        self.data.extend_from_slice(jpeg);
        self.count += 1;
    }

    pub fn finish(mut self) -> Option<Vec<u8>> {
        if self.count == 0 {
            return None;
        }
        self.data[6..8].copy_from_slice(&self.count.to_le_bytes());
        Some(self.data)
    }
}

#[derive(Debug)]
pub struct Frame<'a> {
    pub width: u16,
    pub height: u16,
    pub full: bool,
    pub tiles: Vec<Tile<'a>>,
}

fn u16_at(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

impl<'a> Frame<'a> {
    /// Devuelve `None` si los datos estan truncados o un rectangulo se sale de la imagen.
    pub fn parse(data: &'a [u8]) -> Option<Self> {
        if data.len() < HEADER || data[0] != MAGIC {
            return None;
        }
        let (width, height) = (u16_at(data, 2), u16_at(data, 4));
        if width == 0 || height == 0 || width > 4096 || height > 4096 {
            return None;
        }
        let mut tiles = Vec::new();
        let mut at = HEADER;
        for _ in 0..u16_at(data, 6) {
            let head = data.get(at..at + TILE_HEADER)?;
            let (x, y, w, h) = (u16_at(head, 0), u16_at(head, 2), u16_at(head, 4), u16_at(head, 6));
            let length = u32::from_le_bytes(head[8..12].try_into().ok()?) as usize;
            at += TILE_HEADER;
            let jpeg = data.get(at..at.checked_add(length)?)?;
            at += length;
            if x as u32 + w as u32 > width as u32 || y as u32 + h as u32 > height as u32 {
                return None;
            }
            tiles.push(Tile { x, y, w, h, jpeg });
        }
        (at == data.len()).then_some(Frame { width, height, full: data[1] != 0, tiles })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_rejects_bad_data() {
        let mut writer = FrameWriter::new(100, 50, true);
        writer.push(0, 0, 100, 25, b"uno");
        writer.push(0, 25, 100, 25, b"dos");
        let data = writer.finish().unwrap();
        let frame = Frame::parse(&data).unwrap();
        assert!(frame.full);
        assert_eq!(frame.tiles.len(), 2);
        assert_eq!(frame.tiles[1].jpeg, b"dos");
        for cut in 0..data.len() {
            assert!(Frame::parse(&data[..cut]).is_none());
        }
        let mut outside = FrameWriter::new(10, 10, false);
        outside.push(5, 5, 10, 1, b"x");
        assert!(Frame::parse(&outside.finish().unwrap()).is_none());
        assert!(FrameWriter::new(10, 10, false).finish().is_none());
    }
}

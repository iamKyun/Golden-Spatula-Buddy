//! Read-only compatibility path for screenshot tools that publish a Windows
//! DIB alongside an unusable PNG or DIBV5. Never rewrite the system clipboard.
use arboard::{Error, ImageData};
use clipboard_win::{
    formats::{CF_DIB, CF_DIBV5},
    raw,
};
use image::{codecs::bmp::BmpDecoder, DynamicImage, ImageDecoder};
use std::io::Cursor;

const MAX_PIXELS: usize = 40_000_000;

fn decode(bytes: &[u8]) -> Option<ImageData<'static>> {
    let decoder = BmpDecoder::new_without_file_header(Cursor::new(bytes)).ok()?;
    pixels(decoder)
}

fn pixels(decoder: impl ImageDecoder) -> Option<ImageData<'static>> {
    let (width, height) = decoder.dimensions();
    let (width, height) = (width as usize, height as usize);
    if !(1..=16384).contains(&width)
        || !(1..=8192).contains(&height)
        || width.checked_mul(height)? > MAX_PIXELS
    {
        return None;
    }
    let rgba = DynamicImage::from_decoder(decoder).ok()?.into_rgba8();
    Some(ImageData {
        width,
        height,
        bytes: rgba.into_raw().into(),
    })
}

// Explicit command-line preview for local replay. No path, URL or clipboard write.
pub(super) fn preview_png(input: impl std::io::Read) -> Option<ImageData<'static>> {
    use std::io::Read;
    const LIMIT: u64 = 40 * 1024 * 1024;
    let mut data = Vec::new();
    input.take(LIMIT + 1).read_to_end(&mut data).ok()?;
    if data.len() as u64 > LIMIT {
        return None;
    }
    pixels(image::codecs::png::PngDecoder::new(Cursor::new(data)).ok()?)
}

pub(super) fn read() -> Result<ImageData<'static>, Error> {
    let sequence = clipboard_win::seq_num();
    let first = arboard::Clipboard::new().and_then(|mut clip| clip.get_image());
    let error = match first {
        Ok(image) => return Ok(image),
        Err(Error::ClipboardOccupied) => return Err(Error::ClipboardOccupied),
        Err(error) => error,
    };
    for format in [CF_DIB, CF_DIBV5] {
        let mut bytes = Vec::new();
        {
            let _lock = clipboard_win::Clipboard::new().map_err(|_| Error::ClipboardOccupied)?;
            if sequence != clipboard_win::seq_num() {
                return Err(Error::ClipboardOccupied);
            }
            if !raw::is_format_avail(format)
                || !raw::size(format).is_some_and(|n| n.get() <= MAX_PIXELS * 4 + 65536)
                || raw::get_vec(format, &mut bytes).is_err()
            {
                continue;
            }
        }
        // Release the clipboard before decoding even a large screenshot.
        if let Some(image) = decode(&bytes) {
            return Ok(image);
        }
    }
    Err(error)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dib(height: i32) -> Vec<u8> {
        let mut bytes = Vec::new();
        for value in [
            40u32,
            2,
            height as u32,
            32 << 16 | 1,
            3,
            16,
            0,
            0,
            0,
            0,
            0xff0000,
            0xff00,
            0xff,
        ] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend([0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0]);
        bytes
    }
    #[test]
    fn dib_coordinates_and_masks() {
        for (height, expected) in [
            (2, [[0, 0, 255], [255, 255, 255], [255, 0, 0], [0, 255, 0]]),
            (-2, [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]]),
        ] {
            let im = decode(&dib(height)).unwrap();
            assert_eq!((im.width, im.height), (2, 2));
            for (p, color) in im.bytes.as_chunks::<4>().0.iter().zip(expected) {
                assert_eq!(p[..3], color);
            }
        }
    }
    #[test]
    fn rejects_truncated_and_excessive_images() {
        let mut bytes = dib(6000);
        bytes[4..8].copy_from_slice(&8000u32.to_le_bytes());
        assert!(decode(&bytes).is_none());
        assert!(decode(&dib(2)[..61]).is_none());
        assert!(decode(&[0; 20]).is_none());
        assert!(preview_png(&dib(2)[..]).is_none());
    }
    #[test]
    fn decodes_one_local_png() {
        let mut bytes = Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(3, 2, image::Rgba([9, 18, 240, 255]))
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        let i = preview_png(bytes.get_ref().as_slice()).unwrap();
        assert_eq!((i.width, i.height), (3, 2));
        assert_eq!(i.bytes.as_ref(), [9, 18, 240, 255].repeat(6));
    }
}

//! Pictures on their way out and in.

use std::{io::Cursor, path::Path};

use eframe::egui::ColorImage;
use gamerune_proto::say::{MAX_PICTURE, MAX_SIDE};
use image::{
    DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageReader, Limits,
    codecs::jpeg::{JpegDecoder, JpegEncoder},
    imageops::FilterType,
};

/// A picture that is small enough to be sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ready {
    pub jpeg: Vec<u8>,
    pub width: u16,
    pub height: u16,
}

pub fn from_file(path: &Path) -> Option<Ready> {
    // Enough for any photo, and it keeps a wrong click from filling the memory.
    if std::fs::metadata(path).ok()?.len() > 64 * 1024 * 1024 {
        return None;
    }
    from_bytes(&std::fs::read(path).ok()?)
}

pub fn from_bytes(bytes: &[u8]) -> Option<Ready> {
    let mut reader = ImageReader::new(Cursor::new(bytes));
    let mut limits = Limits::default();
    limits.max_alloc = Some(512 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.with_guessed_format().ok()?.into_decoder().ok()?;
    let turned = decoder.orientation().ok()?;
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    picture.apply_orientation(turned);
    shrink(picture)
}

pub fn from_clipboard(picture: &ColorImage) -> Option<Ready> {
    let [width, height] = picture.resolution().map(|n| u32::try_from(n).ok());
    let bytes = picture
        .pixels()
        .iter()
        .flat_map(|p| p.to_srgba_unmultiplied());
    let picture = image::RgbaImage::from_raw(width?, height?, bytes.collect())?;
    shrink(picture.into())
}

/// Writing it anew also drops what cameras add, such as the place.
fn shrink(picture: DynamicImage) -> Option<Ready> {
    let mut side = u32::from(MAX_SIDE);
    let mut picture = flatten(&picture);
    while side >= 200 {
        if picture.width().max(picture.height()) > side {
            let small = DynamicImage::from(picture).resize(side, side, FilterType::Triangle);
            picture = small.into_rgb8();
        }
        for quality in [88, 76, 62] {
            let mut jpeg = vec![];
            let (width, height) = picture.dimensions();
            JpegEncoder::new_with_quality(&mut jpeg, quality)
                .write_image(&picture, width, height, ExtendedColorType::Rgb8)
                .ok()?;
            if jpeg.len() <= MAX_PICTURE {
                return Some(Ready {
                    jpeg,
                    width: width.try_into().ok()?,
                    height: height.try_into().ok()?,
                });
            }
        }
        side = side * 3 / 4;
    }
    None
}

/// JPEG knows no transparency. Ours lies on the colour of the chat.
fn flatten(picture: &DynamicImage) -> image::RgbImage {
    let ground = crate::theme::FLOOR;
    let ground = [ground.r(), ground.g(), ground.b()];
    let picture = picture.to_rgba8();
    image::RgbImage::from_fn(picture.width(), picture.height(), |x, y| {
        let [r, g, b, a] = picture.get_pixel(x, y).0;
        let mix = |over: u8, under: u8| {
            let a = u16::from(a);
            ((u16::from(over) * a + u16::from(under) * (255 - a)) / 255) as u8
        };
        image::Rgb([mix(r, ground[0]), mix(g, ground[1]), mix(b, ground[2])])
    })
}

/// Reads a picture someone sent. It may be anything, so it is only ever read as
/// a JPEG of the size that is allowed.
pub fn read(jpeg: &[u8], most: Option<u32>) -> Option<ColorImage> {
    let mut decoder = JpegDecoder::new(Cursor::new(jpeg)).ok()?;
    let (width, height) = decoder.dimensions();
    let side = u32::from(MAX_SIDE);
    if width == 0 || height == 0 || width > side || height > side {
        return None;
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(64 * 1024 * 1024);
    decoder.set_limits(limits).ok()?;
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(most) = most.filter(|m| width.max(height) > *m) {
        picture = picture.resize(most, most, FilterType::Triangle);
    }
    let picture = picture.into_rgb8();
    let size = [picture.width() as usize, picture.height() as usize];
    Some(ColorImage::from_rgb(size, &picture))
}

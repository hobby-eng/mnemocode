//! Page images (crates report decision 5, CAP-CARDS-PAGE-IMAGES): the same steps that the PDF
//! writes, drawn in-process with tiny-skia at 300 dpi, as PNG, whose unpainted paper stays
//! transparent, or as JPEG on white. pdftocairo and its pipe go with it.

use std::fmt;

use jpeg_encoder::{ColorType, Encoder, PixelDensity};
use mnemocode::refusal::Refusal;
use mnemocode::secret::SecretBytes;
use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, LineCap, Mask, Paint, PathBuilder, Pattern, Pixmap,
    Rect, SpreadMode, Stroke, Transform,
};
use zeroize::{Zeroize, Zeroizing};

use crate::pdf::WipingBuffer;
use crate::scene::{
    Blend, POINTS_PER_INCH, Page, Path, Picture, Pixels, Rgb, Segment, Step, UiFont,
};

/// The resolution that pages are drawn at as images.
pub const IMAGE_DPI: f64 = 300.0;
/// The quality of a JPEG page, of 100.
pub const JPEG_QUALITY: u8 = 90;
/// [`IMAGE_DPI`] as a PNG file says it, in pixels per metre, so that a page prints at its size.
const PNG_PIXELS_PER_METRE: u32 = (IMAGE_DPI * 1000.0 / 25.4) as u32;

/// An image format of the files of cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    /// A PNG image.
    Png,
    /// A JPEG image.
    Jpg,
}

impl ImageFormat {
    /// The ending of its files.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpg => "jpg",
        }
    }
}

/// Why a page could not be drawn or encoded.
#[derive(Debug)]
pub struct RasterError(String);

impl fmt::Display for RasterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "The page could not be drawn as an image: {}.", self.0)
    }
}

impl std::error::Error for RasterError {}

impl Refusal for RasterError {
    fn code(&self) -> &'static str {
        "export.image-export.page-not-drawn"
    }
}

/// Whole pixels that a page of `points` covers completely, at least one: rounding the size up
/// would cover the last row and column only in part, which then show the paper as a thin line.
#[must_use]
pub fn covered_pixels(points: f64) -> u32 {
    ((points * IMAGE_DPI / POINTS_PER_INCH).floor() as u32).max(1)
}

/// The path of `path`, none for one that holds nothing.
fn skia_path(path: &Path) -> Option<tiny_skia::Path> {
    let mut builder = PathBuilder::new();
    for segment in path {
        match *segment {
            Segment::Move(x, y) => builder.move_to(x as f32, y as f32),
            Segment::Line(x, y) => builder.line_to(x as f32, y as f32),
            Segment::Curve(x1, y1, x2, y2, x, y) => {
                builder.cubic_to(
                    x1 as f32, y1 as f32, x2 as f32, y2 as f32, x as f32, y as f32,
                );
            }
            Segment::Close => builder.close(),
        }
    }
    builder.finish()
}

/// A paint of one colour.
fn paint_of(color: Rgb, opacity: f64, blend: Blend) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(
        Color::from_rgba(
            color.red as f32,
            color.green as f32,
            color.blue as f32,
            opacity as f32,
        )
        .unwrap_or(Color::BLACK),
    );
    paint.anti_alias = true;
    paint.blend_mode = match blend {
        Blend::Normal => BlendMode::SourceOver,
        Blend::Color => BlendMode::Color,
    };
    paint
}

/// The graphics state.
#[derive(Clone)]
struct State {
    transform: Transform,
    clip: Option<Mask>,
}

/// The refusal of an image format of none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoImageFormat;

impl fmt::Display for NoImageFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("The image format must be one of: png, jpg; jpeg is accepted as an alias.")
    }
}

impl std::error::Error for NoImageFormat {}

impl Refusal for NoImageFormat {
    fn code(&self) -> &'static str {
        "export.document-formats.image-format-one-accepted-as-alias"
    }
}

impl ImageFormat {
    /// `value` as an image format, jpeg as jpg; none gives the default, png.
    pub fn parse(value: Option<&str>) -> Result<Self, NoImageFormat> {
        match value {
            None | Some("png") => Ok(Self::Png),
            Some("jpg" | "jpeg") => Ok(Self::Jpg),
            Some(_) => Err(NoImageFormat),
        }
    }
}

/// The width and height of the JPEG `file`.
#[must_use]
pub fn jpeg_size(file: &[u8]) -> Option<(u32, u32)> {
    let mut decoder =
        zune_jpeg::JpegDecoder::new(zune_jpeg::zune_core::bytestream::ZCursor::new(file));
    decoder.decode_headers().ok()?;
    let (width, height) = decoder.dimensions()?;
    Some((u32::try_from(width).ok()?, u32::try_from(height).ok()?))
}

/// Pixels that show the codes of a page or a picture of it, wiped where they end (CORE-24).
struct WipedPixmap(Pixmap);

impl WipedPixmap {
    /// Clear pixels; `what` is empty where there are none.
    fn new(width: u32, height: u32, what: &str) -> Result<Self, RasterError> {
        Pixmap::new(width, height)
            .map(Self)
            .ok_or_else(|| RasterError(format!("an empty {what}")))
    }
}

impl Drop for WipedPixmap {
    fn drop(&mut self) {
        self.0.data_mut().zeroize();
    }
}

/// `picture` as premultiplied pixels.
fn pixmap_of(picture: &Picture) -> Result<WipedPixmap, RasterError> {
    let mut wiped = WipedPixmap::new(picture.width, picture.height, "image")?;
    let decoded;
    let (rgb, alpha) = match &picture.pixels {
        Pixels::Rgb { data, alpha } => (data.as_slice(), alpha.as_deref()),
        Pixels::Jpeg(file) => {
            let mut decoder =
                zune_jpeg::JpegDecoder::new(zune_jpeg::zune_core::bytestream::ZCursor::new(file));
            decoded = decoder
                .decode()
                .map_err(|error| RasterError(error.to_string()))?;
            (decoded.as_slice(), None)
        }
    };
    for (index, pixel) in wiped.0.pixels_mut().iter_mut().enumerate() {
        let opacity = alpha.map_or(255, |alpha| alpha[index]);
        let channel = |at: usize| u16::from(rgb[index * 3 + at]) * u16::from(opacity) / 255;
        if let Some(value) = tiny_skia::PremultipliedColorU8::from_rgba(
            channel(0) as u8,
            channel(1) as u8,
            channel(2) as u8,
            opacity,
        ) {
            *pixel = value;
        }
    }
    Ok(wiped)
}

/// Draws `page` on a new pixmap: JPEG has no transparency, so `white` lays white paper first.
fn drawn(font: &UiFont, page: &Page, white: bool) -> Result<WipedPixmap, RasterError> {
    let (width, height) = (covered_pixels(page.width), covered_pixels(page.height));
    let mut wiped = WipedPixmap::new(width, height, "page")?;
    let pixmap = &mut wiped.0;
    if white {
        pixmap.fill(Color::WHITE);
    }
    let scale = (IMAGE_DPI / POINTS_PER_INCH) as f32;
    // PDF's y runs upwards from the bottom of the page.
    let base = Transform::from_row(scale, 0.0, 0.0, -scale, 0.0, page.height as f32 * scale);
    let mut state = State {
        transform: base,
        clip: None,
    };
    let mut saved = Vec::new();
    for step in &page.steps {
        match step {
            Step::Save => saved.push(state.clone()),
            Step::Restore => {
                if let Some(previous) = saved.pop() {
                    state = previous;
                }
            }
            Step::Transform([a, b, c, d, e, f]) => {
                let matrix = Transform::from_row(
                    *a as f32, *b as f32, *c as f32, *d as f32, *e as f32, *f as f32,
                );
                state.transform = state.transform.pre_concat(matrix);
            }
            Step::Clip { path, even_odd } => {
                let Some(shape) = skia_path(path) else {
                    continue;
                };
                let rule = if *even_odd {
                    FillRule::EvenOdd
                } else {
                    FillRule::Winding
                };
                match &mut state.clip {
                    Some(mask) => mask.intersect_path(&shape, rule, true, state.transform),
                    None => {
                        let mut mask = Mask::new(width, height)
                            .ok_or_else(|| RasterError("an empty page".to_owned()))?;
                        mask.fill_path(&shape, rule, true, state.transform);
                        state.clip = Some(mask);
                    }
                }
            }
            Step::Fill {
                path,
                color,
                opacity,
                blend,
            } => {
                if let Some(shape) = skia_path(path) {
                    let paint = paint_of(*color, *opacity, *blend);
                    pixmap.fill_path(
                        &shape,
                        &paint,
                        FillRule::Winding,
                        state.transform,
                        state.clip.as_ref(),
                    );
                }
            }
            Step::Stroke {
                path,
                color,
                width: line,
                opacity,
            } => {
                if let Some(shape) = skia_path(path) {
                    let paint = paint_of(*color, *opacity, Blend::Normal);
                    let stroke = Stroke {
                        width: *line as f32,
                        line_cap: LineCap::Butt,
                        ..Stroke::default()
                    };
                    pixmap.stroke_path(
                        &shape,
                        &paint,
                        &stroke,
                        state.transform,
                        state.clip.as_ref(),
                    );
                }
            }
            Step::Image { picture, place } => {
                let image = pixmap_of(picture)?;
                let Some(rect) = Rect::from_xywh(
                    place.x as f32,
                    place.y as f32,
                    place.width as f32,
                    place.height as f32,
                ) else {
                    continue;
                };
                // Image space runs from the top: its first row lies at the top of the place.
                let inner = Transform::from_row(
                    place.width as f32 / picture.width as f32,
                    0.0,
                    0.0,
                    -(place.height as f32) / picture.height as f32,
                    place.x as f32,
                    (place.y + place.height) as f32,
                );
                let paint = Paint {
                    anti_alias: true,
                    shader: Pattern::new(
                        image.0.as_ref(),
                        SpreadMode::Pad,
                        FilterQuality::Bicubic,
                        1.0,
                        inner,
                    ),
                    ..Paint::default()
                };
                pixmap.fill_rect(rect, &paint, state.transform, state.clip.as_ref());
            }
            Step::Text {
                glyphs,
                x,
                y,
                size,
                color,
                ..
            } => {
                let paint = paint_of(*color, 1.0, Blend::Normal);
                let mut pen = *x;
                for glyph in glyphs {
                    if let Some(shape) = skia_path(&font.outline(*glyph)) {
                        let place = state.transform.pre_concat(Transform::from_row(
                            *size as f32,
                            0.0,
                            0.0,
                            *size as f32,
                            pen as f32,
                            *y as f32,
                        ));
                        pixmap.fill_path(
                            &shape,
                            &paint,
                            FillRule::Winding,
                            place,
                            state.clip.as_ref(),
                        );
                    }
                    pen += font.advance(*glyph) * size / font.per_em();
                }
            }
        }
    }
    Ok(wiped)
}

/// RGBA pixels as a PNG file.
pub fn png_of(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, RasterError> {
    let mut file = Vec::new();
    write_png(&mut file, (width, height), rgba, None)?;
    Ok(file)
}

/// Writes RGBA pixels to `file` as a PNG file that keeps `kept`, the codes the image shows, where
/// there are any (see [`crate::printed`]).
fn write_png(
    file: impl std::io::Write,
    (width, height): (u32, u32),
    rgba: &[u8],
    kept: Option<&crate::printed::Kept>,
) -> Result<(), RasterError> {
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    // As pdftocairo says them for TS's pages.
    encoder.set_pixel_dims(Some(png::PixelDimensions {
        xppu: PNG_PIXELS_PER_METRE,
        yppu: PNG_PIXELS_PER_METRE,
        unit: png::Unit::Meter,
    }));
    encoder.set_source_srgb(png::SrgbRenderingIntent::RelativeColorimetric);
    encoder
        .write_header()
        .and_then(|mut writer| {
            if let Some(kept) = kept {
                let chunk = crate::printed::png_chunk(kept);
                writer.write_chunk(png::chunk::ChunkType(*b"iTXt"), &chunk)?;
            }
            writer.write_image_data(rgba)
        })
        .map_err(|error| RasterError(error.to_string()))
}

/// `page` as an image file in `format`, held as a secret: it shows the codes.
pub fn page_image(
    font: &UiFont,
    page: &Page,
    format: ImageFormat,
) -> Result<SecretBytes, RasterError> {
    let drawn = drawn(font, page, format == ImageFormat::Jpg)?;
    let pixmap = &drawn.0;
    let (width, height) = (pixmap.width(), pixmap.height());
    // The file keeps the codes as text too: what it leaves as it grows is wiped (CORE-24).
    let mut file = WipingBuffer::default();
    match format {
        ImageFormat::Png => {
            let rgba = Zeroizing::new(pixmap.clone().take_demultiplied());
            write_png(&mut file, (width, height), &rgba, page.kept.as_ref())?;
        }
        ImageFormat::Jpg => {
            let (pixels, _) = pixmap.data().as_chunks::<4>();
            // Room for all of them first: what a growing vector leaves would not be wiped.
            let mut rgb = Zeroizing::new(Vec::with_capacity(pixels.len() * 3));
            for &[red, green, blue, _] in pixels {
                rgb.extend([red, green, blue]);
            }
            let mut encoder = Encoder::new(&mut file, JPEG_QUALITY);
            encoder.set_density(PixelDensity::dpi(IMAGE_DPI as u16));
            encoder
                .encode(&rgb, width as u16, height as u16, ColorType::Rgb)
                .map_err(|error| RasterError(error.to_string()))?;
            if let Some(kept) = &page.kept {
                let image = file.into_secret("a page image");
                file = with_jpeg_segment(&image, &crate::printed::jpeg_segment(kept))
                    .ok_or_else(|| RasterError("the codes do not fit a JPEG file".to_owned()))?;
            }
        }
    }
    Ok(file.into_secret("a page image"))
}

/// Where the JFIF header of an encoded JPEG ends: the start marker and one segment of 16 bytes.
const JFIF_END: usize = 20;

/// The JPEG file `image` with `data` in an application segment after its header. The encoder would
/// take the segment too, but keeps a copy that it frees unwiped (CORE-24).
fn with_jpeg_segment(image: &[u8], data: &[u8]) -> Option<WipingBuffer> {
    let (header, rest) = image.split_at_checked(JFIF_END)?;
    let length = u16::try_from(data.len() + 2).ok()?.to_be_bytes();
    let marker = [0xff, 0xe0 + crate::printed::JPEG_SEGMENT];
    let mut file = WipingBuffer::default();
    for part in [header, &marker, &length, data, rest] {
        std::io::Write::write_all(&mut file, part).ok()?;
    }
    Some(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The segment stands after the header and says its own length; one that a length of two bytes
    /// cannot say is refused.
    #[test]
    fn a_segment_of_a_jpeg_says_its_length() {
        let image = [&[1; JFIF_END][..], &[2, 3]].concat();
        let file = with_jpeg_segment(&image, &[7; 300]).unwrap();
        let length = 302_u16.to_be_bytes();
        let segment = [&[0xff, 0xe1][..], &length, &[7; 300]].concat();
        let expected = [&[1; JFIF_END][..], &segment, &[2, 3]].concat();
        assert_eq!(&file.into_secret("a page image")[..], &expected[..]);
        assert!(with_jpeg_segment(&image, &vec![0; 65_534]).is_none());
    }
}

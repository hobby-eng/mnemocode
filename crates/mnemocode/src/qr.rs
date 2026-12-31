//! QR codes: a payload's matrix at error correction level M, its 720-pixel PNG with the four-module
//! quiet zone of ISO/IEC 18004, and a PNG read back to its text. Every matrix and image is read
//! back with rqrr before it is given out or saved. A PNG is read only after its [`admission`], with
//! inflation bounded to the scanline bytes it counted.

pub mod admission;
pub mod hidden;
mod segments;

use std::fmt;
use std::io::Cursor;

use crate::refusal::Refusal;
use crate::secret::{SecretBytes, SecretText};
use crate::text::utf8::{NotUtf8, strict_utf8};
use admission::{PngError, admit};

/// The blank border of a QR symbol, in modules (ISO/IEC 18004).
pub const QR_QUIET_MODULES: usize = 4;
/// The side of a saved QR image, in pixels: a QR code of a whole share still reads at a glance.
pub const QR_IMAGE_PIXELS: usize = 720;
/// The pixels of a module in the raster a matrix is checked on: crisp at any version.
const CHECK_MODULE_PIXELS: usize = 4;
/// The grey levels between a dark module and a light one, tried in turn: of black on white, of a
/// code in shade, and of a faint one.
const MIDDLE_GREYS: [u8; 3] = [128, 64, 192];
/// One pixel in this many that changes sides of the grey level is noise, no drawn page.
const NOISE_SHARE: usize = 4;
/// How many pixels each side of a pixel becomes for the second reading of an image.
const ENLARGED: usize = 2;

/// The refusals of QR codes, word for word as TS 0.1.0 writes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QrError {
    /// The admission refused the file.
    Png(PngError),
    /// The file did not inflate or decode as its admission promised.
    InvalidPng,
    /// No QR code was found in the image.
    NoCode,
    /// Several QR codes of different texts in one image, where one is read.
    Several,
    /// The code's bytes are no UTF-8 text.
    NotText(NotUtf8),
    /// A matrix or an image made here did not read back as its payload.
    VerificationFailed,
    /// An image of no text.
    Empty,
    /// Both layers do not fit together in a QR at level M.
    TooLarge,
    /// No intact MnemoCode hidden record was found.
    NoHiddenRecord,
}

impl fmt::Display for QrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Png(error) => error.fmt(f),
            Self::InvalidPng => f.write_str("The QR input is not a valid PNG file."),
            Self::NoCode => f.write_str("No readable QR code was found in the PNG file."),
            Self::Several => f.write_str(
                "This picture holds several QR codes with different texts: give a picture of each one alone.",
            ),
            Self::NotText(error) => error.fmt(f),
            Self::TooLarge => f.write_str("The visible text and hidden record do not fit in one QR code."),
            Self::NoHiddenRecord => f.write_str("No valid MnemoCode hidden record was found in the QR image."),
            Self::Empty => f.write_str("QR payload must not be empty."),
            Self::VerificationFailed => f.write_str(
                "QR verification failed: the image is unreadable or does not match the backup. It was not saved. Try creating it again.",
            ),
        }
    }
}

impl std::error::Error for QrError {}

impl Refusal for QrError {
    fn code(&self) -> &'static str {
        match self {
            Self::Png(error) => error.code(),
            Self::InvalidPng => "cli.qr-input.invalid-png-input",
            Self::NoCode => "cli.qr-input.no-readable-qr-code-was-found-png-file",
            Self::Several => "cli.qr-input.several-codes",
            Self::NotText(error) => error.code(),
            Self::VerificationFailed => "export.qr-image.qr-verification-failed",
            Self::TooLarge => "export.qr-image.capacity",
            Self::NoHiddenRecord => "export.qr-image.no-hidden-record",
            Self::Empty => "export.qr-image.qr-payload-not-empty",
        }
    }
}

impl From<PngError> for QrError {
    fn from(error: PngError) -> Self {
        Self::Png(error)
    }
}

/// The modules of a QR symbol, without its quiet zone.
#[derive(Clone)]
pub struct Matrix {
    size: usize,
    dark: Vec<bool>,
}

impl fmt::Debug for Matrix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Matrix")
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}
impl Drop for Matrix {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.dark);
    }
}

impl Matrix {
    /// The modules on a side: 21 to 177.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Whether the module at `row` and `column`, each from 0 and below the size, is dark.
    pub fn is_dark(&self, row: usize, column: usize) -> bool {
        row < self.size && column < self.size && self.dark[row * self.size + column]
    }
}

/// The matrix of `payload` at level M, checked: drawn with integer modules and its quiet zone, and
/// read back as `payload`; refused where it does not.
pub fn matrix(payload: &str) -> Result<Matrix, QrError> {
    // Version 40 at level M holds 2331 bytes, far above any backup or share; a payload past it
    // gives no matrix to check, and fails as one that does not read back would.
    let code = segments::code_of(payload).ok_or(QrError::VerificationFailed)?;
    let matrix = matrix_from_code(&code)?;
    let side = (matrix.size + 2 * QR_QUIET_MODULES) * CHECK_MODULE_PIXELS;
    let mut pixels = SecretBytes::zeroed("a QR raster", side * side);
    draw(&matrix, &mut pixels, side, CHECK_MODULE_PIXELS as f64);
    if !shows(&pixels, side, side, payload) {
        return Err(QrError::VerificationFailed);
    }
    Ok(matrix)
}

fn matrix_from_code(code: &qrcodegen::QrCode) -> Result<Matrix, QrError> {
    let size = usize::try_from(code.size()).map_err(|_| QrError::VerificationFailed)?;
    let mut dark = Vec::with_capacity(size * size);
    for row in 0..code.size() {
        for column in 0..code.size() {
            dark.push(code.get_module(column, row));
        }
    }
    Ok(Matrix { size, dark })
}

/// `matrix` drawn on `pixels`, a square of grey levels `side` wide, with its quiet zone, each module
/// `scale` pixels: node-qrcode's sampling of a module for each pixel, light 255 and dark 0.
fn draw(matrix: &Matrix, pixels: &mut [u8], side: usize, scale: f64) {
    let margin = QR_QUIET_MODULES as f64 * scale;
    for y in 0..side {
        for x in 0..side {
            let (fy, fx) = (y as f64, x as f64);
            let inside = fy >= margin
                && fx >= margin
                && fy < side as f64 - margin
                && fx < side as f64 - margin;
            let dark = inside
                && matrix.is_dark(
                    ((fy - margin) / scale) as usize,
                    ((fx - margin) / scale) as usize,
                );
            pixels[y * side + x] = if dark { 0 } else { 255 };
        }
    }
}

/// Refuses `image`, a PNG made here, unless it reads back as the QR code that shows `payload`.
fn check_shows(image: &[u8], payload: &str) -> Result<(), QrError> {
    let read = validate_png(image).and_then(|()| grey_pixels(image));
    match read {
        Ok((grey, width, height)) if shows(&grey, width, height, payload) => Ok(()),
        _ => Err(QrError::VerificationFailed),
    }
}

/// The PNG image of `payload`, 720 pixels of 8-bit grey with the quiet zone, in a locked buffer:
/// read back as `payload` before it is given out, so that a caller saves only an image that reads.
pub fn png(payload: &str) -> Result<SecretBytes, QrError> {
    if payload.is_empty() {
        return Err(QrError::Empty);
    }
    let matrix = matrix(payload)?;
    let image = png_matrix(&matrix)?;
    check_shows(&image, payload)?;
    Ok(image)
}

fn png_matrix(matrix: &Matrix) -> Result<SecretBytes, QrError> {
    let symbol = matrix.size + 2 * QR_QUIET_MODULES;
    let scale = QR_IMAGE_PIXELS as f64 / symbol as f64;
    let side = (symbol as f64 * scale) as usize;
    let mut pixels = SecretBytes::zeroed("a QR image's pixels", side * side);
    draw(matrix, &mut pixels, side, scale);
    // Room for the whole image at once, stored as it is and more: a growing file would leave copies
    // of it behind that nothing wipes (CORE-24).
    let mut file = Vec::with_capacity(side * (side + 1) + 4096);
    let width = u32::try_from(side).map_err(|_| QrError::VerificationFailed)?;
    let mut encoder = png::Encoder::new(&mut file, width, width);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    // The encoder writes to memory, which refuses nothing: an error is none of these images'.
    let written = encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&pixels));
    let image = SecretBytes::copy_of("a QR image", &file);
    zeroize::Zeroize::zeroize(&mut file);
    written.map_err(|_| QrError::VerificationFailed)?;
    Ok(image)
}

/// The text of the QR code in the PNG `bytes`: admitted, inflated within the scanline bytes the
/// admission counted, decoded, and read with rqrr, also inverted. Refused: what the admission
/// refuses, a file that does not decode as admitted, no code found, several codes of different
/// texts, and bytes of no UTF-8 text.
pub fn read_png(bytes: &[u8]) -> Result<SecretText, QrError> {
    only(read_codes(bytes, Layer::Shown)?)
}

/// What the QR code in the PNG `bytes` holds: the record that it hides, else the text that it
/// shows; refused as [`read_png`] refuses.
pub fn read_one_png(bytes: &[u8]) -> Result<SecretText, QrError> {
    only(read_all_png(bytes)?)
}

/// What every QR code in the PNG `bytes` holds, each once, as [`read_one_png`] reads one: a picture
/// may show the shares of a set side by side.
pub fn read_all_png(bytes: &[u8]) -> Result<Vec<SecretText>, QrError> {
    read_codes(bytes, Layer::Either)
}

/// What a QR code is read for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Layer {
    /// The text that an ordinary scanner shows.
    Shown,
    /// The record that it hides.
    Hidden,
    /// The record where it hides one, else the text.
    Either,
}

/// The most looks at one picture: each finds codes that the look before it missed.
const MOST_LOOKS: usize = 16;

/// The `layer` of every QR code in the PNG `bytes`, each once. The codes read are painted over and
/// the others looked for again: one in shade, inverted or small does not read beside one that is
/// none of these (AUD-029-UI006).
fn read_codes(bytes: &[u8], layer: Layer) -> Result<Vec<SecretText>, QrError> {
    validate_png(bytes)?;
    let (mut grey, width, height) = grey_pixels(bytes)?;
    let mut texts = Vec::new();
    let mut refused = QrError::NoCode;
    for _ in 0..MOST_LOOKS {
        let mut painted = false;
        for code in look(&grey, width, height, layer) {
            painted |= paint_over(&mut grey, width, &code.corners);
            match code.text {
                Ok(text) => add_text(&mut texts, text),
                Err(error) => refused = error,
            }
        }
        if !painted {
            break;
        }
    }
    if texts.is_empty() {
        return Err(refused);
    }
    Ok(texts)
}

/// Paints the four-sided area within `corners` white in `grey`, an image `width` wide; whether that
/// changed a pixel.
fn paint_over(grey: &mut [u8], width: usize, corners: &[(i64, i64); 4]) -> bool {
    let bounds = |values: [i64; 4], end: usize| {
        let least = values.into_iter().min().unwrap_or_default().max(0);
        let most = values.into_iter().max().unwrap_or_default();
        usize::try_from(least).unwrap_or_default()
            ..usize::try_from(most + 1).unwrap_or_default().min(end)
    };
    // On the same side of all four edges, whichever way round they go.
    let within = |x: i64, y: i64| {
        let mut sides = (0..4).map(|at| {
            let ((ax, ay), (bx, by)) = (corners[at], corners[(at + 1) % 4]);
            ((bx - ax) * (y - ay) - (by - ay) * (x - ax)).signum()
        });
        let turn = sides.clone().find(|side| *side != 0);
        sides.all(|side| side == 0 || Some(side) == turn)
    };
    let height = grey.len() / width.max(1);
    let mut changed = false;
    for y in bounds(corners.map(|(_, y)| y), height) {
        for x in bounds(corners.map(|(x, _)| x), width) {
            let pixel = &mut grey[y * width + x];
            if *pixel != u8::MAX && within(x as i64, y as i64) {
                *pixel = u8::MAX;
                changed = true;
            }
        }
    }
    changed
}

/// The one of `texts`, refused where there are several.
fn only(mut texts: Vec<SecretText>) -> Result<SecretText, QrError> {
    match (texts.pop(), texts.is_empty()) {
        (Some(text), true) => Ok(text),
        (Some(_), false) => Err(QrError::Several),
        (None, _) => Err(QrError::NoCode),
    }
}

/// Adds `text` to `texts` unless it is there: one code found twice is one code.
fn add_text(texts: &mut Vec<SecretText>, text: SecretText) {
    if !texts.iter().any(|known| known.as_str() == text.as_str()) {
        texts.push(text);
    }
}

fn validate_png(bytes: &[u8]) -> Result<(), QrError> {
    let admitted = admit(bytes)?;
    // png bounds its own inflation only by its allocation limit: the exact budget comes first.
    let compressed = admitted.compressed_data();
    // Inflated into a buffer of its whole budget, and one byte past it to see an overflow, at
    // once: a growing one would leave copies of the image behind that nothing wipes (CORE-24).
    let mut inflating = SecretBytes::large_zeroed(
        "a PNG's scanlines",
        admitted.filtered_bytes().saturating_add(1),
    );
    let inflated = miniz_oxide::inflate::decompress_slice_iter_to_slice(
        &mut inflating,
        std::iter::once(&compressed[..]),
        true,
        false,
    )
    .map_err(|_| QrError::InvalidPng)?;
    admitted
        .check_inflated_size(inflated)
        .map_err(|_| QrError::InvalidPng)?;
    Ok(())
}

/// The grey level of each pixel of the PNG `bytes`, its width and its height: expanded to 8 bits,
/// alpha laid over white, colors weighted as ITU-R BT.601 weighs them.
fn grey_pixels(bytes: &[u8]) -> Result<(SecretBytes, usize, usize), QrError> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|_| QrError::InvalidPng)?;
    let size = reader.output_buffer_size().ok_or(QrError::InvalidPng)?;
    let mut buffer = SecretBytes::zeroed("a PNG's pixels", size);
    let frame = reader
        .next_frame(&mut buffer)
        .map_err(|_| QrError::InvalidPng)?;
    let (width, height) = (frame.width as usize, frame.height as usize);
    let channels = frame.color_type.samples();
    let mut grey = SecretBytes::zeroed("a QR image's grey levels", width * height);
    for (pixel, level) in grey.iter_mut().enumerate() {
        let row = pixel / width;
        let at = row * frame.line_size + (pixel % width) * channels;
        let sample = |offset: usize| u32::from(buffer.get(at + offset).copied().unwrap_or(255));
        let (color, alpha) = match channels {
            1 => (sample(0), 255),
            2 => (sample(0), sample(1)),
            3 => (
                (299 * sample(0) + 587 * sample(1) + 114 * sample(2)) / 1000,
                255,
            ),
            _ => (
                (299 * sample(0) + 587 * sample(1) + 114 * sample(2)) / 1000,
                sample(3),
            ),
        };
        let over_white = (color * alpha + 255 * (255 - alpha)) / 255;
        *level = u8::try_from(over_white).unwrap_or(u8::MAX);
    }
    Ok((grey, width, height))
}

/// The longest text a QR code holds: 7,089 digits, numeric mode at version 40, level L.
const MOST_QR_TEXT: usize = 7089;

/// A QR code found in a picture: the layer read of it, and its corners in the picture's pixels.
struct Code {
    text: Result<SecretText, QrError>,
    corners: [(i64, i64); 4],
}

/// The `layer` of those of `grids` that hold it, found in an image whose pixels are `scale` to one
/// of the picture's.
fn codes_of<G: rqrr::BitGrid>(grids: &[rqrr::Grid<G>], layer: Layer, scale: i32) -> Vec<Code> {
    let read = |grid: &rqrr::Grid<G>| {
        let hidden = (layer != Layer::Shown)
            .then(|| hidden::read_grid(grid).ok())
            .flatten();
        match (hidden, layer) {
            (Some(record), _) => Some(Ok(record)),
            (None, Layer::Hidden) => None,
            (None, _) => shown_by(grid),
        }
    };
    (grids.iter())
        .filter_map(|grid| {
            Some(Code {
                text: read(grid)?,
                corners: (grid.bounds)
                    .map(|corner| (i64::from(corner.x / scale), i64::from(corner.y / scale))),
            })
        })
        .collect()
}

/// The text that `grid` shows an ordinary scanner; none where it does not decode, and refused where
/// its bytes are no UTF-8 text.
fn shown_by<G: rqrr::BitGrid>(grid: &rqrr::Grid<G>) -> Option<Result<SecretText, QrError>> {
    // Room for the longest text a QR code holds, so that the writer never grows it and leaves no
    // part behind (AUD-019-SEC001).
    let mut bytes = zeroize::Zeroizing::new(Vec::with_capacity(MOST_QR_TEXT));
    grid.decode_to(&mut *bytes).ok()?;
    Some(
        strict_utf8(&bytes, "The QR code")
            .map(|text| SecretText::copy_of("a QR code's text", text))
            .map_err(QrError::NotText),
    )
}

/// Whether more than one pixel in [`NOISE_SHARE`] of `grey` lies on the other side of `middle` than
/// the pixel before it. Such noise holds no page of cards, and rqrr's search of
/// finder patterns, which has no limit of its own, would take minutes over it (CORE-50).
fn changes_at_most_pixels(grey: &[u8], width: usize, middle: u8) -> bool {
    let changes = grey
        .chunks_exact(width.max(1))
        .flat_map(|row| row.windows(2))
        .filter(|pair| (pair[0] < middle) != (pair[1] < middle))
        .count();
    changes > grey.len() / NOISE_SHARE
}

/// The QR codes rqrr finds in `grey`, a `width` × `height` image of grey levels, by the first of
/// the readings that gives their `layer`: as it is, inverted as jsQR's attemptBoth does, then with
/// each pixel as four, black below each of [`MIDDLE_GREYS`]. On a page of cards the modules are 3.5
/// pixels wide, black on white, and rqrr's own threshold, whose window follows the width of the
/// image, loses most of those pages, and a code in shade beside white.
fn look(grey: &[u8], width: usize, height: usize, layer: Layer) -> Vec<Code> {
    for inverted in [false, true] {
        let mut image = rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| {
            let level = grey[y * width + x];
            if inverted { 255 - level } else { level }
        });
        let codes = codes_of(&image.detect_grids(), layer, 1);
        if !codes.is_empty() {
            return codes;
        }
    }
    let (wide, high) = (width * ENLARGED, height * ENLARGED);
    for middle in MIDDLE_GREYS {
        if changes_at_most_pixels(grey, width, middle) {
            continue;
        }
        let mut image = rqrr::PreparedImage::prepare_from_bitmap(wide, high, |x, y| {
            grey[y / ENLARGED * width + x / ENLARGED] < middle
        });
        let codes = codes_of(&image.detect_grids(), layer, ENLARGED as i32);
        if !codes.is_empty() {
            return codes;
        }
    }
    Vec::new()
}

/// Whether the QR code drawn in `grey` shows `payload`, by the first look at it: a code made here is
/// alone in its image.
fn shows(grey: &[u8], width: usize, height: usize, payload: &str) -> bool {
    let codes = look(grey, width, height, Layer::Shown);
    let same = |code: &Code| matches!(&code.text, Ok(text) if text.as_str() == payload);
    !codes.is_empty() && codes.iter().all(same)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The public phrase masked with its test date, in Unicode codes: a backup's payload.
    const PAYLOAD: &str = "MNC1:seedshift:unicode:8F44901950118F44901950118F44901950118F4490194F5C";

    #[test]
    fn a_payload_is_drawn_at_level_m_and_read_back() {
        let matrix = matrix(PAYLOAD).unwrap();
        assert_eq!((matrix.size() - 21) % 4, 0);
        let image = png(PAYLOAD).unwrap();
        assert!(admission::has_signature(&image));
        assert_eq!(read_png(&image).unwrap().as_str(), PAYLOAD);
    }

    /// `codes` drawn side by side in one picture, black on white.
    fn side_by_side(codes: &[&str]) -> Vec<u8> {
        let matrices: Vec<Matrix> = codes.iter().map(|code| matrix(code).unwrap()).collect();
        picture_of(&matrices, |_, level| level)
    }

    /// `matrices` side by side in one picture, `shade` giving the level of each of their pixels.
    fn picture_of(matrices: &[Matrix], shade: impl Fn(usize, u8) -> u8) -> Vec<u8> {
        let side = |matrix: &Matrix| (matrix.size() + 2 * QR_QUIET_MODULES) * CHECK_MODULE_PIXELS;
        let height = matrices.iter().map(side).max().unwrap();
        let width: usize = matrices.iter().map(side).sum();
        let mut rgb = vec![255; width * height * 3];
        let mut left = 0;
        for (number, matrix) in matrices.iter().enumerate() {
            let own = side(matrix);
            let mut pixels = vec![0; own * own];
            draw(matrix, &mut pixels, own, CHECK_MODULE_PIXELS as f64);
            for (at, level) in pixels.iter().enumerate() {
                let place = (at / own * width + left + at % own) * 3;
                rgb[place..place + 3].fill(shade(number, *level));
            }
            left += own;
        }
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, width as u32, height as u32);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&rgb).unwrap();
        writer.finish().unwrap();
        file
    }

    /// Every code of a picture is read, one shown twice once; asked for the one text of a picture,
    /// different codes are refused rather than one of them picked (AUD-029-UI006).
    #[test]
    fn a_picture_of_several_codes_gives_each_and_no_single_one() {
        let both = side_by_side(&[PAYLOAD, "another code"]);
        let texts = read_all_png(&both).unwrap();
        let mut texts: Vec<&str> = texts.iter().map(SecretText::as_str).collect();
        texts.sort_unstable();
        assert_eq!(texts, [PAYLOAD, "another code"]);
        assert_eq!(read_png(&both).unwrap_err(), QrError::Several);
        assert_eq!(QrError::Several.code(), "cli.qr-input.several-codes");
        let twice = side_by_side(&[PAYLOAD, PAYLOAD]);
        assert_eq!(read_png(&twice).unwrap().as_str(), PAYLOAD);
    }

    /// A code in shade, faint or inverted, and one that hides a record, are read beside an ordinary
    /// one, which alone the first look finds; a contact that hides a record is not given besides.
    #[test]
    fn a_code_unlike_the_one_beside_it_is_read_too() {
        let of = |code: &str| matrix(code).unwrap();
        let sorted = |file: &[u8]| {
            let mut texts: Vec<String> = (read_all_png(file).unwrap().iter())
                .map(|text| text.as_str().to_owned())
                .collect();
            texts.sort_unstable();
            texts
        };
        let shades: [fn(u8) -> u8; 4] = [
            |level| if level < 128 { 20 } else { 100 },
            |level| if level < 128 { 15 } else { 110 },
            |level| if level < 128 { 150 } else { 200 },
            |level| 255 - level,
        ];
        for (number, shade) in shades.into_iter().enumerate() {
            for odd in [0, 1] {
                let both = picture_of(&[of(PAYLOAD), of("another code")], |at, level| {
                    if at == odd { shade(level) } else { level }
                });
                assert_eq!(
                    sorted(&both),
                    [PAYLOAD, "another code"],
                    "{number} at {odd}"
                );
                assert_eq!(read_png(&both).unwrap_err(), QrError::Several);
                assert_eq!(read_one_png(&both).unwrap_err(), QrError::Several);
            }
        }
        let hiding = hidden::matrix("https://example.org", PAYLOAD).unwrap();
        let mixed = picture_of(&[hiding, of("another code")], |_, level| level);
        assert_eq!(sorted(&mixed), [PAYLOAD, "another code"]);
        assert_eq!(hidden::read_png(&mixed).unwrap().as_str(), PAYLOAD);
    }

    /// Only what lies within the corners of a code is painted, whichever way round they go, and
    /// corners found in an enlarged image are those of the picture.
    #[test]
    fn the_area_of_a_code_alone_is_painted_over() {
        let round = [(4, 1), (7, 4), (4, 7), (1, 4)];
        let mut other = round;
        other.reverse();
        for corners in [round, other] {
            let mut grey = vec![0; 9 * 10];
            assert!(paint_over(&mut grey, 9, &corners));
            for (at, level) in grey.iter().enumerate() {
                let within = (at % 9).abs_diff(4) + (at / 9).abs_diff(4) <= 3;
                assert_eq!(*level, if within { 255 } else { 0 }, "{at}");
            }
            assert!(!paint_over(&mut grey, 9, &corners));
        }
        let (grey, width, height) = grey_pixels(&png(PAYLOAD).unwrap()).unwrap();
        let plain = look(&grey, width, height, Layer::Shown);
        let (wide, high) = (width * ENLARGED, height * ENLARGED);
        let mut image = rqrr::PreparedImage::prepare_from_bitmap(wide, high, |x, y| {
            grey[y / ENLARGED * width + x / ENLARGED] < 128
        });
        let enlarged = codes_of(&image.detect_grids(), Layer::Shown, ENLARGED as i32);
        for (one, two) in plain[0].corners.iter().zip(&enlarged[0].corners) {
            assert!(one.0.abs_diff(two.0) <= 2 && one.1.abs_diff(two.1) <= 2);
        }
    }

    /// An image made here is given out only where it reads back as its own text, alone.
    #[test]
    fn an_image_of_another_text_is_refused() {
        assert_eq!(check_shows(&png(PAYLOAD).unwrap(), PAYLOAD), Ok(()));
        for image in [
            png("another code").unwrap().to_vec(),
            side_by_side(&[PAYLOAD, "another code"]),
        ] {
            let checked = check_shows(&image, PAYLOAD);
            assert_eq!(checked, Err(QrError::VerificationFailed));
        }
    }

    #[test]
    fn noise_is_told_from_a_drawn_code_and_gets_no_long_search() {
        let side = 1024;
        let mut state = 0x2545_u32;
        let noise: Vec<u8> = (0..side * side)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 24) as u8
            })
            .collect();
        assert!(
            MIDDLE_GREYS
                .iter()
                .all(|middle| changes_at_most_pixels(&noise, side, *middle))
        );
        assert!(look(&noise, side, side, Layer::Either).is_empty());
        let matrix = matrix(PAYLOAD).unwrap();
        let drawn = (matrix.size() + 2 * QR_QUIET_MODULES) * CHECK_MODULE_PIXELS;
        let mut pixels = vec![0; drawn * drawn];
        draw(&matrix, &mut pixels, drawn, CHECK_MODULE_PIXELS as f64);
        assert!(!changes_at_most_pixels(&pixels, drawn, 128));
    }

    #[test]
    fn a_matrix_keeps_level_m_where_its_version_has_room_for_more() {
        for payload in ["MNC1:seedshift:english:abandon", PAYLOAD] {
            let matrix = matrix(payload).unwrap();
            let side = (matrix.size() + 2 * QR_QUIET_MODULES) * CHECK_MODULE_PIXELS;
            let mut pixels = vec![0; side * side];
            draw(&matrix, &mut pixels, side, CHECK_MODULE_PIXELS as f64);
            let mut image = rqrr::PreparedImage::prepare_from_greyscale(side, side, |x, y| {
                pixels[y * side + x]
            });
            let grids = image.detect_grids();
            let (meta, _) = grids[0].decode().unwrap();
            // The format bits of level M are 00.
            assert_eq!(meta.ecc_level, 0, "{payload}");
        }
    }

    #[test]
    fn the_image_keeps_four_modules_of_quiet_zone_on_every_side() {
        let image = png(PAYLOAD).unwrap();
        let (grey, width, height) = grey_pixels(&image).unwrap();
        assert_eq!((width, height), (QR_IMAGE_PIXELS, QR_IMAGE_PIXELS));
        let dark: Vec<(usize, usize)> = (0..width * height)
            .filter(|&pixel| grey[pixel] < 128)
            .map(|pixel| (pixel % width, pixel / width))
            .collect();
        let left = dark.iter().map(|&(x, _)| x).min().unwrap();
        let right = dark.iter().map(|&(x, _)| x).max().unwrap();
        let top = dark.iter().map(|&(_, y)| y).min().unwrap();
        let bottom = dark.iter().map(|&(_, y)| y).max().unwrap();
        let modules = matrix(PAYLOAD).unwrap().size();
        let module_pixels = (right - left + 1) as f64 / modules as f64;
        let quiet: Vec<usize> = [left, width - 1 - right, top, height - 1 - bottom]
            .iter()
            .map(|&pixels| (pixels as f64 / module_pixels).round() as usize)
            .collect();
        assert_eq!(quiet, [4, 4, 4, 4]);
    }

    #[test]
    fn an_image_without_a_code_and_a_damaged_file_are_refused() {
        // One white pixel: its row's filter byte and its level, compressed as zlib.
        let white = miniz_oxide::deflate::compress_to_vec_zlib(&[0, 255], 6);
        let blank = admission::synthetic::image(&[
            &admission::synthetic::header(1, 1, 8, 0, 0),
            &admission::synthetic::chunk(b"IDAT", &white),
        ]);
        assert_eq!(read_png(&blank).unwrap_err(), QrError::NoCode);
        let not_inflating = admission::synthetic::image(&[
            &admission::synthetic::header(1, 1, 8, 0, 0),
            &admission::synthetic::chunk(b"IDAT", &[0]),
        ]);
        assert_eq!(read_png(&not_inflating).unwrap_err(), QrError::InvalidPng);
        assert_eq!(
            read_png(b"not a png").unwrap_err().code(),
            "core.png-admission.not-png"
        );
        assert_eq!(
            QrError::VerificationFailed.code(),
            "export.qr-image.qr-verification-failed"
        );
    }
}

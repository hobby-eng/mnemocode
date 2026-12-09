//! Create a benign unrelated PNG QR code from a public static URL.
use std::fs::File;

fn main() {
    let path = std::env::args_os().nth(1).expect("PNG path");
    let qr =
        qrcodegen::QrCode::encode_text("https://example.org/contact", qrcodegen::QrCodeEcc::Medium)
            .expect("QR");
    let module_size = 8;
    let border = 4;
    let pixels = (qr.size() + 2 * border) * module_size;
    let mut data = Vec::new();
    for y in 0..pixels {
        for x in 0..pixels {
            data.push(
                if qr.get_module(x / module_size - border, y / module_size - border) {
                    0
                } else {
                    255
                },
            );
        }
    }
    let mut encoder = png::Encoder::new(
        File::create(path).expect("output file"),
        pixels as u32,
        pixels as u32,
    );
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .expect("PNG header")
        .write_image_data(&data)
        .expect("PNG pixels");
}

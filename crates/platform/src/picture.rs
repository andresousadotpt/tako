use std::ptr::null_mut;

use objc2_core_foundation::{
    CFBoolean, CFData, CFDictionary, CFMutableData, CFNumber, CFRetained, CFString, CFType,
    CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGContext, CGImage,
    CGImageAlphaInfo, CGInterpolationQuality, kCGColorSpaceSRGB,
};
use objc2_image_io::{
    CGImageDestination, CGImageSource, kCGImageSourceCreateThumbnailFromImageAlways,
    kCGImageSourceCreateThumbnailWithTransform, kCGImageSourceThumbnailMaxPixelSize,
};

const BITS_PER_COLOR: usize = 8;
const READ_AT_MOST: i32 = 1024;
const PNG: &str = "public.png";

pub fn square_png(picture: &[u8], side: u16) -> Option<Vec<u8>> {
    let whole = upright(picture)?;
    let middle = middle_of(&whole, side)?;
    as_png(&middle)
}

fn upright(picture: &[u8]) -> Option<CFRetained<CGImage>> {
    let yes: &CFType = CFBoolean::new(true).as_ref();
    let most = CFNumber::new_i32(READ_AT_MOST);
    let data = CFData::from_bytes(picture);
    unsafe {
        let options = CFDictionary::<CFString, CFType>::from_slices(
            &[
                kCGImageSourceCreateThumbnailFromImageAlways,
                kCGImageSourceCreateThumbnailWithTransform,
                kCGImageSourceThumbnailMaxPixelSize,
            ],
            &[yes, yes, most.as_ref()],
        );
        let source = CGImageSource::with_data(&data, None)?;
        source.thumbnail_at_index(0, Some(options.as_opaque()))
    }
}

fn middle_of(whole: &CGImage, side: u16) -> Option<CFRetained<CGImage>> {
    let (width, height) = (CGImage::width(Some(whole)), CGImage::height(Some(whole)));
    let pixels = usize::from(side);
    let colors = unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) }?;
    let canvas = unsafe {
        CGBitmapContextCreate(
            null_mut(),
            pixels,
            pixels,
            BITS_PER_COLOR,
            0,
            Some(&colors),
            CGImageAlphaInfo::PremultipliedLast.0,
        )
    }?;
    CGContext::set_interpolation_quality(Some(&canvas), CGInterpolationQuality::High);
    CGContext::draw_image(
        Some(&canvas),
        covering(width as f64, height as f64, f64::from(side)),
        Some(whole),
    );
    CGBitmapContextCreateImage(Some(&canvas))
}

fn covering(width: f64, height: f64, side: f64) -> CGRect {
    let scale = side / width.min(height);
    let (width, height) = (width * scale, height * scale);
    let corner = CGPoint::new((side - width) / 2., (side - height) / 2.);
    CGRect::new(corner, CGSize::new(width, height))
}

fn as_png(picture: &CGImage) -> Option<Vec<u8>> {
    let written = CFMutableData::new(None, 0)?;
    let png = CFString::from_static_str(PNG);
    let is_written = unsafe {
        let file = CGImageDestination::with_data(&written, &png, 1, None)?;
        file.add_image(picture, None);
        file.finalize()
    };
    is_written.then(|| written.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const SIDE: u16 = 16;
    const GIF: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\xff\x00\x00\x00\x00\x00\x2c\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02\x44\x01\x00\x3b";

    fn png_of(width: u32, height: u32, color: impl Fn(u32) -> [u8; 4]) -> Vec<u8> {
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        let pixels = (0..width * height).flat_map(|pixel| color(pixel % width));
        let pixels: Vec<u8> = pixels.collect();
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&pixels).unwrap();
        writer.finish().unwrap();
        file
    }

    fn pixels_of(file: &[u8]) -> (u32, u32, Vec<[u8; 4]>) {
        let mut reader = png::Decoder::new(std::io::Cursor::new(file))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let shown = reader.next_frame(&mut pixels).unwrap();
        assert_eq!(shown.color_type, png::ColorType::Rgba);
        let (pixels, _) = pixels[..shown.buffer_size()].as_chunks::<4>();
        (shown.width, shown.height, pixels.to_vec())
    }

    #[test]
    fn a_wide_picture_keeps_its_middle() {
        let wide = png_of(90, 30, |x| if (30..60).contains(&x) { RED } else { BLUE });
        let (width, height, pixels) = pixels_of(&square_png(&wide, SIDE).unwrap());
        assert_eq!((width, height), (16, 16));
        let middle = &pixels[8 * 16 + 2..8 * 16 + 14];
        assert!(
            middle.iter().all(|[red, _, blue, _]| red > blue),
            "{middle:?}"
        );
    }

    #[test]
    fn a_small_gif_becomes_a_png_of_the_same_size() {
        let (width, height, pixels) = pixels_of(&square_png(GIF, SIDE).unwrap());
        assert_eq!((width, height), (16, 16));
        assert!(pixels.iter().all(|[red, _, blue, _]| red > blue));
    }

    #[test]
    fn a_text_is_no_picture() {
        assert_eq!(square_png(b"not a picture", SIDE), None);
        assert_eq!(square_png(b"", SIDE), None);
    }
}

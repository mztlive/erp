//! 验证来源图片的实际格式、解码尺寸与内容摘要。

use std::io::Cursor;

use image::{ImageFormat, ImageReader};
use sha2::{Digest, Sha256};
use zune_jpeg::JpegDecoder;

use super::DownloadedSourceImage;
use super::transport::MAX_SOURCE_IMAGE_BYTES;
use crate::{Error, Result};

pub(super) struct VerifiedSourceImage {
    pub bytes: Vec<u8>,
    pub content_type: &'static str,
    pub extension: &'static str,
    pub digest: String,
}

pub(super) fn validate(downloaded: DownloadedSourceImage) -> Result<VerifiedSourceImage> {
    let bytes = downloaded.bytes;
    if bytes.is_empty() || bytes.len() > MAX_SOURCE_IMAGE_BYTES {
        return Err(invalid_image());
    }

    let format = image::guess_format(&bytes).map_err(|_| invalid_image())?;
    let (content_type, extension) = match format {
        ImageFormat::Png => ("image/png", "png"),
        ImageFormat::Jpeg => ("image/jpeg", "jpg"),
        ImageFormat::WebP => ("image/webp", "webp"),
        _ => return Err(invalid_image()),
    };
    if downloaded.content_type.is_some_and(|mime| {
        !mime.split(';').next().is_some_and(|value| value.trim().eq_ignore_ascii_case(content_type))
    }) {
        return Err(crate::errors::messages::source_media::supplier_image_mismatch());
    }
    decode(&bytes, format)?;

    let digest = hex::encode(Sha256::digest(&bytes));
    Ok(VerifiedSourceImage { bytes, content_type, extension, digest })
}

fn decode(bytes: &[u8], format: ImageFormat) -> Result<()> {
    if format == ImageFormat::Jpeg {
        let mut decoder = JpegDecoder::new(Cursor::new(bytes));
        decoder.decode_headers().map_err(|_| invalid_image())?;
        let info = decoder.info().ok_or_else(invalid_image)?;
        check_dimensions(u32::from(info.width), u32::from(info.height))?;
        decoder.decode().map_err(|_| invalid_image())?;
    } else {
        let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
        reader.limits(image_decode_limits());
        let dimensions = reader.into_dimensions().map_err(|_| invalid_image())?;
        check_dimensions(dimensions.0, dimensions.1)?;
        let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
        reader.limits(image_decode_limits());
        reader.decode().map_err(|_| invalid_image())?;
    }
    Ok(())
}

const MAX_IMAGE_DIM: u32 = 8192;
const MAX_IMAGE_PIXELS: u64 = 12_000_000;
const MAX_IMAGE_ALLOC_BYTES: u64 = 48 * 1024 * 1024;

fn image_decode_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIM);
    limits.max_image_height = Some(MAX_IMAGE_DIM);
    limits.max_alloc = Some(MAX_IMAGE_ALLOC_BYTES);
    limits
}

fn check_dimensions(width: u32, height: u32) -> Result<()> {
    if width == 0
        || height == 0
        || width > MAX_IMAGE_DIM
        || height > MAX_IMAGE_DIM
        || u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS
    {
        return Err(invalid_image());
    }
    Ok(())
}

fn invalid_image() -> Error {
    crate::errors::messages::source_media::invalid_image_supplier_image_invalid()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_dimensions_caps_side_length_and_total_pixels() {
        assert!(check_dimensions(8192, 1464).is_ok());
        assert!(check_dimensions(8193, 1).is_err());
        assert!(check_dimensions(1, 8193).is_err());
        assert!(check_dimensions(4000, 3001).is_err());
    }
}

//! Копирование PNG Share Card (data URL) в системный буфер обмена.

#[cfg(not(any(target_os = "android", target_os = "ios")))]
const PNG_DATA_URL_PREFIX: &str = "data:image/png;base64,";

/// Декодирует PNG data URL (с опциональным префиксом `data:image/png;base64,`)
/// в `(width, height, rgba_bytes)`.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn decode_png_data_url_rgba(data_url: &str) -> Result<(usize, usize, Vec<u8>), String> {
    use base64::Engine;

    let trimmed = data_url.trim();
    if trimmed.is_empty() {
        return Err("Пустой data URL изображения".into());
    }

    let b64 = trimmed
        .strip_prefix(PNG_DATA_URL_PREFIX)
        .unwrap_or(trimmed)
        .trim();
    if b64.is_empty() {
        return Err("Отсутствуют base64-данные изображения".into());
    }

    let png_bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| format!("Ошибка декодирования base64 PNG: {e}"))?;

    let img = image::load_from_memory(&png_bytes)
        .map_err(|e| format!("Ошибка декодирования PNG: {e}"))?;
    let rgba = img.to_rgba8();
    let width = rgba.width() as usize;
    let height = rgba.height() as usize;
    Ok((width, height, rgba.into_raw()))
}

/// Копирует PNG-изображение из data URL в буфер обмена ОС (Windows / macOS / Linux).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn copy_png_data_url_to_clipboard(data_url: &str) -> Result<(), String> {
    let (width, height, rgba) = decode_png_data_url_rgba(data_url)?;
    let mut cb = arboard::Clipboard::new()
        .map_err(|e| format!("Не удалось открыть буфер обмена: {e}"))?;
    cb.set_image(arboard::ImageData {
        width,
        height,
        bytes: std::borrow::Cow::Owned(rgba),
    })
    .map_err(|e| format!("Не удалось скопировать изображение в буфер обмена: {e}"))
}

/// Заглушка для Android / iOS: копирование картинки в системный буфер обмена доступно только на ПК.
#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn copy_png_data_url_to_clipboard(_data_url: &str) -> Result<(), String> {
    Err("Копирование картинки в буфер обмена поддерживается на ПК.".into())
}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod tests {
    use super::decode_png_data_url_rgba;
    use base64::Engine;
    use image::{ImageFormat, Rgba, RgbaImage};
    use std::io::Cursor;

    #[test]
    fn decodes_tiny_png_data_url_to_rgba() {
        let mut img = RgbaImage::new(2, 2);
        img.put_pixel(0, 0, Rgba([29, 185, 84, 255]));
        img.put_pixel(1, 0, Rgba([255, 255, 255, 255]));
        img.put_pixel(0, 1, Rgba([18, 18, 18, 255]));
        img.put_pixel(1, 1, Rgba([0, 0, 0, 128]));

        let mut png_bytes = Vec::new();
        img.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .expect("encode 2x2 PNG");

        let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
        let data_url = format!("data:image/png;base64,{b64}");

        let (w, h, rgba) = decode_png_data_url_rgba(&data_url).expect("decode PNG data URL");
        assert_eq!(w, 2);
        assert_eq!(h, 2);
        assert_eq!(rgba.len(), 16);
        assert_eq!(&rgba[0..4], &[29, 185, 84, 255]);
        assert_eq!(&rgba[4..8], &[255, 255, 255, 255]);
        assert_eq!(&rgba[8..12], &[18, 18, 18, 255]);
        assert_eq!(&rgba[12..16], &[0, 0, 0, 128]);

        // Также проверяем декодирование сырого base64 без data-URL префикса
        let (w2, h2, rgba2) = decode_png_data_url_rgba(&b64).expect("decode raw base64 PNG");
        assert_eq!((w2, h2, rgba2), (w, h, rgba));
    }

    #[test]
    fn rejects_empty_and_invalid_data_urls() {
        assert!(decode_png_data_url_rgba("").is_err());
        assert!(decode_png_data_url_rgba("data:image/png;base64,").is_err());
        assert!(decode_png_data_url_rgba("data:image/png;base64,!!!not-base64!!!").is_err());
        assert!(decode_png_data_url_rgba("data:image/png;base64,aGVsbG8=").is_err());
    }
}

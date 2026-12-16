//! Неизменяемый логотип учреждения: исходный PNG встроен в приложение.
//! Пустые поля исключаются только при отображении; исходный файл не изменяется.
use eframe::egui;
const LOGO: &[u8] = include_bytes!("../../../assets/icons/institution-logo-transparent.png");
const WINDOW_ICON: &[u8] = include_bytes!("../../../assets/icons/institution-logo.png");
pub fn logo() -> Result<image::RgbaImage, image::ImageError> {
    trimmed_logo(LOGO, true)
}
fn trimmed_logo(bytes: &[u8], transparent: bool) -> Result<image::RgbaImage, image::ImageError> {
    let original = image::load_from_memory(bytes)?.to_rgba8();
    let mut bounds = (original.width(), original.height(), 0, 0);
    for (x, y, pixel) in original.enumerate_pixels() {
        if (transparent && pixel[3] >= 8)
            || (!transparent && pixel[3] > 0 && pixel.0[0..3].iter().any(|value| *value < 245))
        {
            bounds.0 = bounds.0.min(x);
            bounds.1 = bounds.1.min(y);
            bounds.2 = bounds.2.max(x);
            bounds.3 = bounds.3.max(y);
        }
    }
    if bounds.0 > bounds.2 || bounds.1 > bounds.3 {
        return Ok(original);
    }
    let left = bounds.0.saturating_sub(4);
    let top = bounds.1.saturating_sub(4);
    let right = (bounds.2 + 5).min(original.width());
    let bottom = (bounds.3 + 5).min(original.height());
    Ok(image::imageops::crop_imm(&original, left, top, right - left, bottom - top).to_image())
}
pub fn window_icon() -> Option<egui::IconData> {
    let logo = trimmed_logo(WINDOW_ICON, false).ok()?;
    let fitted = image::DynamicImage::ImageRgba8(logo)
        .resize(256, 256, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let mut square = image::RgbaImage::from_pixel(256, 256, image::Rgba([255, 255, 255, 255]));
    image::imageops::overlay(
        &mut square,
        &fitted,
        i64::from((256 - fitted.width()) / 2),
        i64::from((256 - fitted.height()) / 2),
    );
    Some(egui::IconData {
        rgba: square.into_raw(),
        width: 256,
        height: 256,
    })
}

use osd_core::{MonitorInfo, NormPoint, NormRect, PhysicalPoint};
use regex::Regex;

/// Coordinate format emitted by different VLMs and grounding models.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoordFormat {
    Norm1000,
    Norm1,
    Pixel,
    QwenBox,
    UiTars,
}

impl CoordFormat {
    pub fn from_str_name(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "norm1000" | "0-1000" => Self::Norm1000,
            "norm1" | "0-1" => Self::Norm1,
            "pixel" | "pixel_abs" => Self::Pixel,
            "qwen_box" => Self::QwenBox,
            "uitars" | "ui_tars" => Self::UiTars,
            _ => Self::Norm1000,
        }
    }
}

/// Convert normalized [0, 1000] monitor coordinates to physical desktop coordinates,
/// handling multi-monitor origins (including negative coordinates) and DPI scaling.
pub fn norm1000_to_physical(pt: NormPoint, monitor: &MonitorInfo) -> PhysicalPoint {
    let cx = pt.x.clamp(0.0, 1000.0) / 1000.0;
    let cy = pt.y.clamp(0.0, 1000.0) / 1000.0;
    let px = monitor.origin_x + (cx * (monitor.width_px.saturating_sub(1)) as f64).round() as i32;
    let py = monitor.origin_y + (cy * (monitor.height_px.saturating_sub(1)) as f64).round() as i32;
    PhysicalPoint { x: px, y: py }
}

/// Convert physical desktop coordinates to normalized [0, 1000] space on a monitor.
pub fn physical_to_norm1000(pt: PhysicalPoint, monitor: &MonitorInfo) -> NormPoint {
    let w = (monitor.width_px.max(1)) as f64;
    let h = (monitor.height_px.max(1)) as f64;
    let rx = ((pt.x - monitor.origin_x) as f64 / w * 1000.0).clamp(0.0, 1000.0);
    let ry = ((pt.y - monitor.origin_y) as f64 / h * 1000.0).clamp(0.0, 1000.0);
    NormPoint { x: rx, y: ry }
}

/// Convert a physical bounding rectangle to normalized [0, 1000] rect.
pub fn physical_rect_to_norm1000(
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    monitor: &MonitorInfo,
) -> [f64; 4] {
    let tl = physical_to_norm1000(PhysicalPoint { x: left, y: top }, monitor);
    let br = physical_to_norm1000(PhysicalPoint { x: right, y: bottom }, monitor);
    [tl.x, tl.y, br.x, br.y]
}

/// Center point of a normalized rect [x1, y1, x2, y2].
pub fn rect_center(rect: [f64; 4]) -> NormPoint {
    NormPoint {
        x: ((rect[0] + rect[2]) * 0.5).clamp(0.0, 1000.0),
        y: ((rect[1] + rect[3]) * 0.5).clamp(0.0, 1000.0),
    }
}

/// Map a normalized point inside a zoomed crop back to full-monitor normalized coordinates.
pub fn crop_point_to_screen(crop_pt: NormPoint, crop_region: NormRect) -> NormPoint {
    let x = crop_region.x1 + (crop_pt.x.clamp(0.0, 1000.0) / 1000.0) * (crop_region.x2 - crop_region.x1);
    let y = crop_region.y1 + (crop_pt.y.clamp(0.0, 1000.0) / 1000.0) * (crop_region.y2 - crop_region.y1);
    NormPoint {
        x: x.clamp(0.0, 1000.0),
        y: y.clamp(0.0, 1000.0),
    }
}

/// Normalize coordinates from any supported model format into [0, 1000] space.
pub fn normalize_model_point(
    x: f64,
    y: f64,
    format: CoordFormat,
    image_width: u32,
    image_height: u32,
) -> NormPoint {
    match format {
        CoordFormat::Norm1000 | CoordFormat::QwenBox | CoordFormat::UiTars => NormPoint {
            x: x.clamp(0.0, 1000.0),
            y: y.clamp(0.0, 1000.0),
        },
        CoordFormat::Norm1 => NormPoint {
            x: (x * 1000.0).clamp(0.0, 1000.0),
            y: (y * 1000.0).clamp(0.0, 1000.0),
        },
        CoordFormat::Pixel => NormPoint {
            x: (x / image_width.max(1) as f64 * 1000.0).clamp(0.0, 1000.0),
            y: (y / image_height.max(1) as f64 * 1000.0).clamp(0.0, 1000.0),
        },
    }
}

/// Parse vendor coordinate tokens from freeform model output:
/// - Qwen `<box>(x1,y1),(x2,y2)</box>` or `<|box_start|>(x1,y1),(x2,y2)<|box_end|>`
/// - UI-TARS `start_box='(x,y)'` or `click(x, y)`
/// - JSON `[x, y]`
pub fn parse_vendor_point(text: &str, format: CoordFormat, img_w: u32, img_h: u32) -> Option<NormPoint> {
    // 4-coord box: (x1, y1), (x2, y2) or [x1, y1, x2, y2]
    let box_re = Regex::new(r"\((\d+(?:\.\d+)?)\s*,\s*(\d+(?:\.\d+)?)\)\s*,?\s*\((\d+(?:\.\d+)?)\s*,\s*(\d+(?:\.\d+)?)\)").ok()?;
    if let Some(c) = box_re.captures(text) {
        let x1: f64 = c[1].parse().ok()?;
        let y1: f64 = c[2].parse().ok()?;
        let x2: f64 = c[3].parse().ok()?;
        let y2: f64 = c[4].parse().ok()?;
        return Some(normalize_model_point((x1 + x2) * 0.5, (y1 + y2) * 0.5, format, img_w, img_h));
    }

    // 2-coord point: (x, y) or [x, y]
    let pt_re = Regex::new(r"[\(\[]\s*(\d+(?:\.\d+)?)\s*,\s*(\d+(?:\.\d+)?)\s*[\)\]]").ok()?;
    if let Some(c) = pt_re.captures(text) {
        let x: f64 = c[1].parse().ok()?;
        let y: f64 = c[2].parse().ok()?;
        // Heuristic: if values <= 1.0 and both have fractional parts, treat as norm1
        let effective = if x <= 1.0 && y <= 1.0 && (x > 0.0 || y > 0.0) && (x.fract() != 0.0 || y.fract() != 0.0) {
            CoordFormat::Norm1
        } else {
            format
        };
        return Some(normalize_model_point(x, y, effective, img_w, img_h));
    }

    None
}

/// Convert logical points to physical pixels given DPI scale factor.
pub fn logical_to_physical(logical: f64, scale_factor: f64) -> i32 {
    (logical * scale_factor.max(0.5)).round() as i32
}

/// Find the monitor containing a physical point, falling back to primary.
pub fn monitor_for_point<'a>(pt: PhysicalPoint, monitors: &'a [MonitorInfo]) -> Option<&'a MonitorInfo> {
    monitors
        .iter()
        .find(|m| {
            pt.x >= m.origin_x
                && pt.x < m.origin_x + m.width_px as i32
                && pt.y >= m.origin_y
                && pt.y < m.origin_y + m.height_px as i32
        })
        .or_else(|| monitors.iter().find(|m| m.is_primary))
        .or_else(|| monitors.first())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn primary_1080p() -> MonitorInfo {
        MonitorInfo {
            id: 1,
            name: "Primary".into(),
            origin_x: 0,
            origin_y: 0,
            width_px: 1920,
            height_px: 1080,
            scale_factor: 1.25,
            is_primary: true,
        }
    }

    fn left_4k_monitor() -> MonitorInfo {
        MonitorInfo {
            id: 2,
            name: "Left4K".into(),
            origin_x: -3840,
            origin_y: -200,
            width_px: 3840,
            height_px: 2160,
            scale_factor: 1.5,
            is_primary: false,
        }
    }

    #[test]
    fn roundtrip_primary_and_negative_origin() {
        let m = left_4k_monitor();
        let p = norm1000_to_physical(NormPoint { x: 500.0, y: 500.0 }, &m);
        assert_eq!(p.x, -3840 + 1920);
        assert_eq!(p.y, -200 + 1080);
        let back = physical_to_norm1000(p, &m);
        assert!((back.x - 500.0).abs() < 1.0);
        assert!((back.y - 500.0).abs() < 1.0);
    }

    #[test]
    fn crop_transform_maps_to_screen() {
        let region = NormRect {
            x1: 800.0,
            y1: 100.0,
            x2: 1000.0,
            y2: 300.0,
        };
        let pt = crop_point_to_screen(NormPoint { x: 500.0, y: 250.0 }, region);
        assert!((pt.x - 900.0).abs() < 0.01);
        assert!((pt.y - 150.0).abs() < 0.01);
    }

    #[test]
    fn parses_qwen_box_and_uitars() {
        let q = parse_vendor_point("<box>(100,200),(300,400)</box>", CoordFormat::QwenBox, 1280, 720).unwrap();
        assert!((q.x - 200.0).abs() < 0.01);
        assert!((q.y - 300.0).abs() < 0.01);

        let u = parse_vendor_point("click(start_box='(450, 820)')", CoordFormat::UiTars, 1280, 720).unwrap();
        assert!((u.x - 450.0).abs() < 0.01);
        assert!((u.y - 820.0).abs() < 0.01);

        let n1 = parse_vendor_point("[0.5, 0.25]", CoordFormat::Norm1000, 1280, 720).unwrap();
        assert!((n1.x - 500.0).abs() < 0.01);
        assert!((n1.y - 250.0).abs() < 0.01);
    }

    #[test]
    fn monitor_lookup_handles_multi_display() {
        let monitors = vec![primary_1080p(), left_4k_monitor()];
        let found = monitor_for_point(PhysicalPoint { x: -100, y: 100 }, &monitors).unwrap();
        assert_eq!(found.id, 2);
        let fallback = monitor_for_point(PhysicalPoint { x: 99999, y: 99999 }, &monitors).unwrap();
        assert_eq!(fallback.id, 1);
    }
}

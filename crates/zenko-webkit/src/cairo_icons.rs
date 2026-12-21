//! Pure-Rust SVG-primitive-to-Cairo vector icon & window-emblem rasterizer.
//!
//! Renders all 10 declarative `icons.rs` vector packs (`<path>`, `<circle>`, `<rect>`, `<polygon>`)
//! and the desktop window emblem directly onto in-process `cairo_image_surface_t` buffers without
//! invoking `gdk_pixbuf_loader` (`librsvg` / `glycin-svg` / `glycin-image-rs`), saving ~12 MB PSS
//! and eliminating 2 background OS worker processes on every launch.

use crate::ffi::{
    CAIRO_FORMAT_ARGB32, CAIRO_LINE_CAP_BUTT, CAIRO_LINE_CAP_ROUND, CAIRO_LINE_CAP_SQUARE,
    CAIRO_LINE_JOIN_BEVEL, CAIRO_LINE_JOIN_MITER, CAIRO_LINE_JOIN_ROUND, WebKitApi,
};
use crate::icons::{ChromeIcon, render_gtk_icon_svg};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::f64::consts::{PI, TAU};
use std::ffi::{c_int, c_void};
use std::ptr;
use zenko_browser_core::ZBROWSER_CAIRO_ICON_CACHE_MAX;

#[derive(Debug, Clone, PartialEq, Eq)]
struct IconCacheKey {
    pack_id: String,
    icon_key: &'static str,
    color_hex: String,
    bg_hex: String,
    size_px: u32,
}

struct CachedSurfaceEntry {
    key: IconCacheKey,
    surface: *mut c_void,
    destroy_fn: unsafe extern "C" fn(*mut c_void),
}

impl Drop for CachedSurfaceEntry {
    fn drop(&mut self) {
        if !self.surface.is_null() {
            unsafe { (self.destroy_fn)(self.surface) };
            self.surface = ptr::null_mut();
        }
    }
}

thread_local! {
    static CAIRO_ICON_CACHE: RefCell<VecDeque<CachedSurfaceEntry>> =
        RefCell::new(VecDeque::with_capacity(64));
}

/// Clears all cached Cairo icon surfaces (e.g., on theme switch or shutdown).
pub fn clear_cairo_icon_cache() {
    CAIRO_ICON_CACHE.with(|cell| {
        if let Ok(mut cache) = cell.try_borrow_mut() {
            cache.clear();
        }
    });
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rgba {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl Rgba {
    pub(crate) fn from_hex(hex: &str, fallback: Self) -> Self {
        let s = hex.trim().trim_start_matches('#');
        let bytes = s.as_bytes();
        let hex_digit = |b: u8| -> Option<u8> {
            match b {
                b'0'..=b'9' => Some(b - b'0'),
                b'a'..=b'f' => Some(10 + (b - b'a')),
                b'A'..=b'F' => Some(10 + (b - b'A')),
                _ => None,
            }
        };
        if bytes.len() == 6 {
            let (Some(r1), Some(r2), Some(g1), Some(g2), Some(b1), Some(b2)) = (
                hex_digit(bytes[0]),
                hex_digit(bytes[1]),
                hex_digit(bytes[2]),
                hex_digit(bytes[3]),
                hex_digit(bytes[4]),
                hex_digit(bytes[5]),
            ) else {
                return fallback;
            };
            Self {
                r: ((r1 << 4) | r2) as f64 / 255.0,
                g: ((g1 << 4) | g2) as f64 / 255.0,
                b: ((b1 << 4) | b2) as f64 / 255.0,
                a: 1.0,
            }
        } else if bytes.len() == 3 {
            let (Some(r), Some(g), Some(b)) =
                (hex_digit(bytes[0]), hex_digit(bytes[1]), hex_digit(bytes[2]))
            else {
                return fallback;
            };
            Self {
                r: ((r << 4) | r) as f64 / 255.0,
                g: ((g << 4) | g) as f64 / 255.0,
                b: ((b << 4) | b) as f64 / 255.0,
                a: 1.0,
            }
        } else {
            fallback
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct SvgElem<'a> {
    pub tag: &'a str,
    pub attrs: Vec<(&'a str, &'a str)>,
}

impl<'a> SvgElem<'a> {
    pub(crate) fn attr(&self, name: &str) -> Option<&'a str> {
        self.attrs
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| *v)
    }

    pub(crate) fn attr_f64(&self, name: &str) -> Option<f64> {
        self.attr(name).and_then(|s| s.trim().parse::<f64>().ok())
    }
}

/// Deterministic, zero-regex scanner extracting flat SVG tags and their quoted attributes.
pub(crate) fn parse_svg_elements(svg: &str) -> Vec<SvgElem<'_>> {
    let mut out = Vec::new();
    let bytes = svg.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let Some(rel) = svg[i..].find('<') else {
            break;
        };
        i += rel + 1;
        if i >= bytes.len() || bytes[i] == b'/' || bytes[i] == b'!' || bytes[i] == b'?' {
            continue;
        }
        let tag_start = i;
        while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-') {
            i += 1;
        }
        let tag = &svg[tag_start..i];
        let mut attrs = Vec::new();
        while i < bytes.len() {
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= bytes.len() || bytes[i] == b'>' {
                i = i.saturating_add(1);
                break;
            }
            if bytes[i] == b'/' {
                i += 1;
                if i < bytes.len() && bytes[i] == b'>' {
                    i += 1;
                }
                break;
            }
            let k_start = i;
            while i < bytes.len()
                && !bytes[i].is_ascii_whitespace()
                && bytes[i] != b'='
                && bytes[i] != b'>'
                && bytes[i] != b'/'
            {
                i += 1;
            }
            let key = &svg[k_start..i];
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && bytes[i] == b'=' {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                    let quote = bytes[i];
                    i += 1;
                    let v_start = i;
                    while i < bytes.len() && bytes[i] != quote {
                        i += 1;
                    }
                    let val = &svg[v_start..i];
                    if i < bytes.len() {
                        i += 1;
                    }
                    if !key.is_empty() {
                        attrs.push((key, val));
                    }
                }
            }
        }
        if !tag.is_empty() {
            out.push(SvgElem { tag, attrs });
        }
    }
    out
}

/// Deterministic SVG path number/flag cursor supporting tight coordinates like `12-4.5.3` or `01`.
struct PathCursor<'a> {
    s: &'a str,
    b: &'a [u8],
    i: usize,
}

impl<'a> PathCursor<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            s,
            b: s.as_bytes(),
            i: 0,
        }
    }

    fn skip_sep(&mut self) {
        while self.i < self.b.len()
            && (self.b[self.i].is_ascii_whitespace() || self.b[self.i] == b',')
        {
            self.i += 1;
        }
    }

    fn peek_cmd(&mut self) -> Option<u8> {
        self.skip_sep();
        self.b
            .get(self.i)
            .copied()
            .filter(|c| c.is_ascii_alphabetic())
    }

    fn next_f64(&mut self) -> Option<f64> {
        self.skip_sep();
        let start = self.i;
        if self.i >= self.b.len() {
            return None;
        }
        if matches!(self.b[self.i], b'+' | b'-') {
            self.i += 1;
        }
        let mut saw_digit = false;
        while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
            saw_digit = true;
            self.i += 1;
        }
        if self.i < self.b.len() && self.b[self.i] == b'.' {
            self.i += 1;
            while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
                saw_digit = true;
                self.i += 1;
            }
        }
        if !saw_digit {
            self.i = start;
            return None;
        }
        if self.i < self.b.len() && matches!(self.b[self.i], b'e' | b'E') {
            let exp_pos = self.i;
            self.i += 1;
            if self.i < self.b.len() && matches!(self.b[self.i], b'+' | b'-') {
                self.i += 1;
            }
            let mut exp_digits = false;
            while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
                exp_digits = true;
                self.i += 1;
            }
            if !exp_digits {
                self.i = exp_pos;
            }
        }
        self.s[start..self.i].parse::<f64>().ok()
    }

    fn next_flag(&mut self) -> Option<bool> {
        self.skip_sep();
        match self.b.get(self.i).copied() {
            Some(b'0') => {
                self.i += 1;
                Some(false)
            }
            Some(b'1') => {
                self.i += 1;
                Some(true)
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum PathOp {
    MoveTo(f64, f64),
    LineTo(f64, f64),
    CurveTo(f64, f64, f64, f64, f64, f64),
    Close,
}

/// Converts an SVG elliptical arc `(x1, y1) -> (x2, y2)` into cubic Bézier curves
/// per W3C SVG 1.1 Implementation Notes F.6.5–F.6.6.
#[allow(clippy::too_many_arguments)]
fn append_svg_arc_as_cubics(
    out: &mut Vec<PathOp>,
    x1: f64,
    y1: f64,
    mut rx: f64,
    mut ry: f64,
    phi_deg: f64,
    large_arc: bool,
    sweep: bool,
    x2: f64,
    y2: f64,
) {
    if (x1 - x2).abs() < 1e-6 && (y1 - y2).abs() < 1e-6 {
        return;
    }
    rx = rx.abs();
    ry = ry.abs();
    if rx < 1e-6 || ry < 1e-6 {
        out.push(PathOp::LineTo(x2, y2));
        return;
    }
    let phi = phi_deg.to_radians();
    let (sin_p, cos_p) = phi.sin_cos();

    let dx2 = (x1 - x2) * 0.5;
    let dy2 = (y1 - y2) * 0.5;
    let x1p = cos_p * dx2 + sin_p * dy2;
    let y1p = -sin_p * dx2 + cos_p * dy2;

    let mut rx_sq = rx * rx;
    let mut ry_sq = ry * ry;
    let x1p_sq = x1p * x1p;
    let y1p_sq = y1p * y1p;

    let lambda = x1p_sq / rx_sq + y1p_sq / ry_sq;
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
        rx_sq = rx * rx;
        ry_sq = ry * ry;
    }

    let num = (rx_sq * ry_sq - rx_sq * y1p_sq - ry_sq * x1p_sq).max(0.0);
    let den = (rx_sq * y1p_sq + ry_sq * x1p_sq).max(1e-12);
    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let coef = sign * (num / den).sqrt();
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * (-ry * x1p / rx);

    let cx = cos_p * cxp - sin_p * cyp + (x1 + x2) * 0.5;
    let cy = sin_p * cxp + cos_p * cyp + (y1 + y2) * 0.5;

    let vec_angle = |ux: f64, uy: f64, vx: f64, vy: f64| -> f64 {
        let dot = ux * vx + uy * vy;
        let len = ((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt().max(1e-12);
        let cos_a = (dot / len).clamp(-1.0, 1.0);
        let a = cos_a.acos();
        if ux * vy - uy * vx < 0.0 { -a } else { a }
    };

    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = vec_angle(1.0, 0.0, ux, uy);
    let mut dtheta = vec_angle(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += TAU;
    }

    let segs = (dtheta.abs() / (PI * 0.5)).ceil().max(1.0) as usize;
    let delta = dtheta / (segs as f64);
    let alpha = (4.0 / 3.0) * (delta * 0.25).tan();

    let mut t = theta1;
    for _ in 0..segs {
        let t2 = t + delta;
        let (st1, ct1) = t.sin_cos();
        let (st2, ct2) = t2.sin_cos();

        let p1x = ct1 - alpha * st1;
        let p1y = st1 + alpha * ct1;
        let p2x = ct2 + alpha * st2;
        let p2y = st2 - alpha * ct2;

        let map = |ex: f64, ey: f64| -> (f64, f64) {
            let sx = ex * rx;
            let sy = ey * ry;
            (cos_p * sx - sin_p * sy + cx, sin_p * sx + cos_p * sy + cy)
        };
        let (c1x, c1y) = map(p1x, p1y);
        let (c2x, c2y) = map(p2x, p2y);
        let (ex, ey) = map(ct2, st2);
        out.push(PathOp::CurveTo(c1x, c1y, c2x, c2y, ex, ey));
        t = t2;
    }
}

/// Flattens an SVG `d="..."` string into absolute Cairo-ready path operations.
pub(crate) fn parse_svg_path_ops(d: &str) -> Vec<PathOp> {
    let mut out = Vec::new();
    let mut cur = PathCursor::new(d);
    let mut cmd: u8 = 0;
    let (mut cx, mut cy) = (0.0f64, 0.0f64);
    let (mut sx, mut sy) = (0.0f64, 0.0f64);
    let mut last_ctrl: Option<(f64, f64)> = None;

    loop {
        if let Some(next_c) = cur.peek_cmd() {
            cmd = next_c;
            cur.i += 1;
        } else if cmd == 0 {
            break;
        }
        match cmd {
            b'M' | b'm' => {
                let Some(x) = cur.next_f64() else { break };
                let Some(y) = cur.next_f64() else { break };
                let (nx, ny) = if cmd == b'm' { (cx + x, cy + y) } else { (x, y) };
                out.push(PathOp::MoveTo(nx, ny));
                cx = nx;
                cy = ny;
                sx = nx;
                sy = ny;
                last_ctrl = None;
                cmd = if cmd == b'm' { b'l' } else { b'L' };
            }
            b'L' | b'l' => {
                let Some(x) = cur.next_f64() else { break };
                let Some(y) = cur.next_f64() else { break };
                let (nx, ny) = if cmd == b'l' { (cx + x, cy + y) } else { (x, y) };
                out.push(PathOp::LineTo(nx, ny));
                cx = nx;
                cy = ny;
                last_ctrl = None;
            }
            b'H' | b'h' => {
                let Some(x) = cur.next_f64() else { break };
                let nx = if cmd == b'h' { cx + x } else { x };
                out.push(PathOp::LineTo(nx, cy));
                cx = nx;
                last_ctrl = None;
            }
            b'V' | b'v' => {
                let Some(y) = cur.next_f64() else { break };
                let ny = if cmd == b'v' { cy + y } else { y };
                out.push(PathOp::LineTo(cx, ny));
                cy = ny;
                last_ctrl = None;
            }
            b'C' | b'c' => {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    cur.next_f64(),
                    cur.next_f64(),
                    cur.next_f64(),
                    cur.next_f64(),
                    cur.next_f64(),
                    cur.next_f64(),
                ) else {
                    break;
                };
                let (ax1, ay1, ax2, ay2, ax, ay) = if cmd == b'c' {
                    (cx + x1, cy + y1, cx + x2, cy + y2, cx + x, cy + y)
                } else {
                    (x1, y1, x2, y2, x, y)
                };
                out.push(PathOp::CurveTo(ax1, ay1, ax2, ay2, ax, ay));
                last_ctrl = Some((ax2, ay2));
                cx = ax;
                cy = ay;
            }
            b'S' | b's' => {
                let (Some(x2), Some(y2), Some(x), Some(y)) = (
                    cur.next_f64(),
                    cur.next_f64(),
                    cur.next_f64(),
                    cur.next_f64(),
                ) else {
                    break;
                };
                let (ax1, ay1) = match last_ctrl {
                    Some((lx, ly)) => (2.0 * cx - lx, 2.0 * cy - ly),
                    None => (cx, cy),
                };
                let (ax2, ay2, ax, ay) = if cmd == b's' {
                    (cx + x2, cy + y2, cx + x, cy + y)
                } else {
                    (x2, y2, x, y)
                };
                out.push(PathOp::CurveTo(ax1, ay1, ax2, ay2, ax, ay));
                last_ctrl = Some((ax2, ay2));
                cx = ax;
                cy = ay;
            }
            b'A' | b'a' => {
                let (Some(rx), Some(ry), Some(rot), Some(la), Some(sw), Some(x), Some(y)) = (
                    cur.next_f64(),
                    cur.next_f64(),
                    cur.next_f64(),
                    cur.next_flag(),
                    cur.next_flag(),
                    cur.next_f64(),
                    cur.next_f64(),
                ) else {
                    break;
                };
                let (nx, ny) = if cmd == b'a' { (cx + x, cy + y) } else { (x, y) };
                append_svg_arc_as_cubics(&mut out, cx, cy, rx, ry, rot, la, sw, nx, ny);
                cx = nx;
                cy = ny;
                last_ctrl = None;
            }
            b'Z' | b'z' => {
                out.push(PathOp::Close);
                cx = sx;
                cy = sy;
                last_ctrl = None;
                cmd = 0;
            }
            _ => break,
        }
    }
    out
}

fn parse_points(raw: &str) -> Vec<(f64, f64)> {
    let mut cur = PathCursor::new(raw);
    let mut pts = Vec::new();
    while let (Some(x), Some(y)) = (cur.next_f64(), cur.next_f64()) {
        pts.push((x, y));
    }
    pts
}

fn resolve_paint(val: Option<&str>, default_val: Option<Rgba>, primary: Rgba, bg: Rgba) -> Option<Rgba> {
    let Some(raw) = val.map(str::trim) else {
        return default_val;
    };
    if raw.is_empty() || raw.eq_ignore_ascii_case("none") {
        return None;
    }
    if raw.eq_ignore_ascii_case("currentColor") {
        return Some(primary);
    }
    if raw.starts_with("var(--bg") {
        return Some(bg);
    }
    Some(Rgba::from_hex(raw, primary))
}

unsafe fn draw_rounded_rect(
    api: &WebKitApi,
    cr: *mut c_void,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    rx: f64,
) {
    let r = rx.min(w * 0.5).min(h * 0.5).max(0.0);
    if r <= 0.01 {
        if let Some(rect) = api.cairo_rectangle {
            unsafe { rect(cr, x, y, w, h) };
        }
        return;
    }
    let (Some(new_sub), Some(arc), Some(close)) = (
        api.cairo_new_sub_path,
        api.cairo_arc,
        api.cairo_close_path,
    ) else {
        return;
    };
    unsafe {
        new_sub(cr);
        arc(cr, x + w - r, y + r, r, -PI * 0.5, 0.0);
        arc(cr, x + w - r, y + h - r, r, 0.0, PI * 0.5);
        arc(cr, x + r, y + h - r, r, PI * 0.5, PI);
        arc(cr, x + r, y + r, r, PI, 1.5 * PI);
        close(cr);
    }
}

/// Renders an icon from the active vector pack onto a newly created `CAIRO_FORMAT_ARGB32`
/// `cairo_image_surface_t*` (caller must `cairo_surface_destroy`). Zero `gdk_pixbuf_loader` calls!
pub fn render_cairo_icon_surface(
    api: &WebKitApi,
    pack_id: &str,
    icon: ChromeIcon,
    color_hex: &str,
    bg_hex: &str,
    size_px: u32,
) -> *mut c_void {
    let (
        Some(surf_new),
        Some(cr_new),
        Some(cr_destroy),
        Some(scale),
        Some(set_rgba),
        Some(set_lw),
        Some(set_cap),
        Some(set_join),
        Some(new_path),
        Some(move_to),
        Some(line_to),
        Some(curve_to),
        Some(arc),
        Some(close_path),
        Some(fill),
        Some(fill_preserve),
        Some(stroke),
    ) = (
        api.cairo_image_surface_create,
        api.cairo_create,
        api.cairo_destroy,
        api.cairo_scale,
        api.cairo_set_source_rgba,
        api.cairo_set_line_width,
        api.cairo_set_line_cap,
        api.cairo_set_line_join,
        api.cairo_new_path,
        api.cairo_move_to,
        api.cairo_line_to,
        api.cairo_curve_to,
        api.cairo_arc,
        api.cairo_close_path,
        api.cairo_fill,
        api.cairo_fill_preserve,
        api.cairo_stroke,
    ) else {
        return ptr::null_mut();
    };

    let sz = size_px.clamp(10, 128) as c_int;
    let svg = render_gtk_icon_svg(pack_id, icon, color_hex, bg_hex, size_px);
    let elems = parse_svg_elements(&svg);
    if elems.is_empty() {
        return ptr::null_mut();
    }

    let primary = Rgba::from_hex(
        color_hex,
        Rgba {
            r: 0.96,
            g: 0.96,
            b: 0.96,
            a: 1.0,
        },
    );
    let bg = Rgba::from_hex(
        bg_hex,
        Rgba {
            r: 0.04,
            g: 0.04,
            b: 0.04,
            a: 1.0,
        },
    );

    let mut root_sw = 1.75f64;
    let mut root_cap = CAIRO_LINE_CAP_ROUND;
    let mut root_join = CAIRO_LINE_JOIN_ROUND;
    let mut root_stroke = Some(primary);
    let mut root_fill: Option<Rgba> = None;

    if let Some(root) = elems.iter().find(|e| e.tag == "svg") {
        if let Some(sw) = root.attr_f64("stroke-width") {
            root_sw = sw;
        }
        root_cap = match root.attr("stroke-linecap") {
            Some("butt") => CAIRO_LINE_CAP_BUTT,
            Some("square") => CAIRO_LINE_CAP_SQUARE,
            _ => CAIRO_LINE_CAP_ROUND,
        };
        root_join = match root.attr("stroke-linejoin") {
            Some("miter") => CAIRO_LINE_JOIN_MITER,
            Some("bevel") => CAIRO_LINE_JOIN_BEVEL,
            _ => CAIRO_LINE_JOIN_ROUND,
        };
        root_stroke = resolve_paint(root.attr("stroke"), Some(primary), primary, bg);
        root_fill = resolve_paint(root.attr("fill"), None, primary, bg);
    }

    unsafe {
        let surface = surf_new(CAIRO_FORMAT_ARGB32, sz, sz);
        if surface.is_null() {
            return ptr::null_mut();
        }
        let cr = cr_new(surface);
        if cr.is_null() {
            (api.cairo_surface_destroy)(surface);
            return ptr::null_mut();
        }
        let factor = (sz as f64) / 24.0;
        scale(cr, factor, factor);

        for elem in &elems {
            if elem.tag == "svg" {
                continue;
            }
            new_path(cr);
            match elem.tag {
                "path" => {
                    let Some(d) = elem.attr("d") else { continue };
                    for op in parse_svg_path_ops(d) {
                        match op {
                            PathOp::MoveTo(x, y) => move_to(cr, x, y),
                            PathOp::LineTo(x, y) => line_to(cr, x, y),
                            PathOp::CurveTo(x1, y1, x2, y2, x, y) => {
                                curve_to(cr, x1, y1, x2, y2, x, y)
                            }
                            PathOp::Close => close_path(cr),
                        }
                    }
                }
                "circle" => {
                    let cx = elem.attr_f64("cx").unwrap_or(0.0);
                    let cy = elem.attr_f64("cy").unwrap_or(0.0);
                    let r = elem.attr_f64("r").unwrap_or(0.0);
                    if r > 0.0 {
                        arc(cr, cx, cy, r, 0.0, TAU);
                    }
                }
                "rect" => {
                    let x = elem.attr_f64("x").unwrap_or(0.0);
                    let y = elem.attr_f64("y").unwrap_or(0.0);
                    let w = elem.attr_f64("width").unwrap_or(0.0);
                    let h = elem.attr_f64("height").unwrap_or(0.0);
                    let rx = elem.attr_f64("rx").unwrap_or(0.0);
                    if w > 0.0 && h > 0.0 {
                        draw_rounded_rect(api, cr, x, y, w, h, rx);
                    }
                }
                "polygon" => {
                    let Some(raw_pts) = elem.attr("points") else {
                        continue;
                    };
                    let pts = parse_points(raw_pts);
                    if let Some((x0, y0)) = pts.first().copied() {
                        move_to(cr, x0, y0);
                        for (x, y) in pts.iter().skip(1).copied() {
                            line_to(cr, x, y);
                        }
                        close_path(cr);
                    }
                }
                _ => continue,
            }

            let fill_c = resolve_paint(elem.attr("fill"), root_fill, primary, bg);
            let fill_op = elem.attr_f64("fill-opacity").unwrap_or(1.0).clamp(0.0, 1.0);
            let stroke_c = resolve_paint(elem.attr("stroke"), root_stroke, primary, bg);
            let sw = elem.attr_f64("stroke-width").unwrap_or(root_sw);

            if let Some(fc) = fill_c {
                set_rgba(cr, fc.r, fc.g, fc.b, fc.a * fill_op);
                if stroke_c.is_some() && sw > 0.0 {
                    fill_preserve(cr);
                } else {
                    fill(cr);
                }
            }
            if let Some(sc) = stroke_c
                && sw > 0.0
            {
                set_rgba(cr, sc.r, sc.g, sc.b, sc.a);
                set_lw(cr, sw);
                set_cap(cr, root_cap);
                set_join(cr, root_join);
                stroke(cr);
            }
        }

        if let Some(flush) = api.cairo_surface_flush {
            flush(surface);
        }
        cr_destroy(cr);
        surface
    }
}

/// Builds a native GTK3 `GtkImage*` directly from a bounded LRU-cached in-process Cairo icon
/// surface (`ZBROWSER_CAIRO_ICON_CACHE_MAX` entries, zero `gdk_pixbuf_loader` / `glycin-svg`).
pub fn build_cairo_icon_image(
    api: &WebKitApi,
    pack_id: &str,
    icon: ChromeIcon,
    color_hex: &str,
    bg_hex: &str,
    size_px: u32,
) -> *mut c_void {
    let key = IconCacheKey {
        pack_id: pack_id.to_string(),
        icon_key: icon.key(),
        color_hex: color_hex.to_string(),
        bg_hex: bg_hex.to_string(),
        size_px,
    };

    let cached_surface = api.cairo_surface_reference.and_then(|ref_fn| {
        CAIRO_ICON_CACHE.with(|cell| {
            let mut cache = cell.try_borrow_mut().ok()?;
            let pos = cache.iter().position(|e| e.key == key)?;
            let entry = cache.remove(pos)?;
            let ptr = unsafe { ref_fn(entry.surface) };
            cache.push_back(entry);
            Some(ptr)
        })
    });

    let surface = match cached_surface {
        Some(s) if !s.is_null() => s,
        _ => {
            let fresh = render_cairo_icon_surface(api, pack_id, icon, color_hex, bg_hex, size_px);
            if fresh.is_null() {
                return ptr::null_mut();
            }
            if let Some(ref_fn) = api.cairo_surface_reference {
                CAIRO_ICON_CACHE.with(|cell| {
                    if let Ok(mut cache) = cell.try_borrow_mut() {
                        if cache.len() >= ZBROWSER_CAIRO_ICON_CACHE_MAX {
                            let _ = cache.pop_front();
                        }
                        let retained = unsafe { ref_fn(fresh) };
                        if !retained.is_null() {
                            cache.push_back(CachedSurfaceEntry {
                                key,
                                surface: retained,
                                destroy_fn: api.cairo_surface_destroy,
                            });
                        }
                    }
                });
            }
            fresh
        }
    };
    unsafe {
        if let Some(from_surf) = api.gtk_image_new_from_surface {
            let img = from_surf(surface);
            (api.cairo_surface_destroy)(surface);
            return img;
        }
        if let (Some(pb_from_surf), Some(img_from_pb)) = (
            api.gdk_pixbuf_get_from_surface,
            api.gtk_image_new_from_pixbuf,
        ) {
            let sz = size_px.clamp(10, 128) as c_int;
            let pb = pb_from_surf(surface, 0, 0, sz, sz);
            (api.cairo_surface_destroy)(surface);
            if !pb.is_null() {
                let img = img_from_pb(pb);
                (api.g_object_unref)(pb);
                return img;
            }
            return ptr::null_mut();
        }
        (api.cairo_surface_destroy)(surface);
        ptr::null_mut()
    }
}

/// Renders a crisp 64×64 Obsidian Vermilion Zenko window emblem into a `GdkPixbuf*` using
/// pure in-process Cairo + `gdk_pixbuf_get_from_surface` (zero `gdk_pixbuf_loader` / `glycin-image-rs`).
pub fn render_zenko_window_icon_pixbuf(api: &WebKitApi) -> *mut c_void {
    let (
        Some(surf_new),
        Some(cr_new),
        Some(cr_destroy),
        Some(set_rgba),
        Some(set_lw),
        Some(set_cap),
        Some(set_join),
        Some(new_path),
        Some(move_to),
        Some(line_to),
        Some(fill),
        Some(stroke),
        Some(pb_from_surf),
    ) = (
        api.cairo_image_surface_create,
        api.cairo_create,
        api.cairo_destroy,
        api.cairo_set_source_rgba,
        api.cairo_set_line_width,
        api.cairo_set_line_cap,
        api.cairo_set_line_join,
        api.cairo_new_path,
        api.cairo_move_to,
        api.cairo_line_to,
        api.cairo_fill,
        api.cairo_stroke,
        api.gdk_pixbuf_get_from_surface,
    ) else {
        return ptr::null_mut();
    };

    const SZ: c_int = 64;
    unsafe {
        let surface = surf_new(CAIRO_FORMAT_ARGB32, SZ, SZ);
        if surface.is_null() {
            return ptr::null_mut();
        }
        let cr = cr_new(surface);
        if cr.is_null() {
            (api.cairo_surface_destroy)(surface);
            return ptr::null_mut();
        }
        // Obsidian rounded squircle ground (#0a0a0b) + hairline border (#26262b)
        new_path(cr);
        draw_rounded_rect(api, cr, 3.0, 3.0, 58.0, 58.0, 14.0);
        set_rgba(cr, 10.0 / 255.0, 10.0 / 255.0, 11.0 / 255.0, 1.0);
        fill(cr);

        new_path(cr);
        draw_rounded_rect(api, cr, 3.5, 3.5, 57.0, 57.0, 13.5);
        set_rgba(cr, 38.0 / 255.0, 38.0 / 255.0, 43.0 / 255.0, 1.0);
        set_lw(cr, 1.5);
        stroke(cr);

        // Vermilion Zenko Z emblem (#ea5829)
        new_path(cr);
        move_to(cr, 18.0, 19.0);
        line_to(cr, 46.0, 19.0);
        line_to(cr, 20.5, 45.0);
        line_to(cr, 46.0, 45.0);
        set_rgba(cr, 234.0 / 255.0, 88.0 / 255.0, 41.0 / 255.0, 1.0);
        set_lw(cr, 6.2);
        set_cap(cr, CAIRO_LINE_CAP_ROUND);
        set_join(cr, CAIRO_LINE_JOIN_ROUND);
        stroke(cr);

        if let Some(flush) = api.cairo_surface_flush {
            flush(surface);
        }
        cr_destroy(cr);

        let pb = pb_from_surf(surface, 0, 0, SZ, SZ);
        (api.cairo_surface_destroy)(surface);
        pb
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_browser_core::ZBROWSER_ICON_PACKS;

    #[test]
    fn svg_parser_handles_all_registered_icon_packs_with_finite_geometry() {
        let icons = [
            ChromeIcon::Sidebar,
            ChromeIcon::Back,
            ChromeIcon::Forward,
            ChromeIcon::Reload,
            ChromeIcon::Plus,
            ChromeIcon::Bookmark,
            ChromeIcon::BookmarkFilled,
            ChromeIcon::DevTools,
            ChromeIcon::Pause,
            ChromeIcon::Play,
            ChromeIcon::Home,
            ChromeIcon::Bookmarks,
            ChromeIcon::Search,
            ChromeIcon::Settings,
            ChromeIcon::Shield,
            ChromeIcon::ShieldOff,
            ChromeIcon::Reader,
            ChromeIcon::Camera,
            ChromeIcon::Command,
            ChromeIcon::Pin,
            ChromeIcon::Globe,
            ChromeIcon::WinMin,
            ChromeIcon::WinMax,
            ChromeIcon::WinClose,
        ];
        for pack in ZBROWSER_ICON_PACKS {
            for icon in icons {
                let svg = render_gtk_icon_svg(pack.id, icon, "#ea5829", "#0a0a0b", 16);
                let elems = parse_svg_elements(&svg);
                assert!(
                    elems.len() >= 2,
                    "pack {} icon {:?} had too few SVG elements",
                    pack.id,
                    icon
                );
                for elem in &elems {
                    if elem.tag == "path" {
                        let ops = parse_svg_path_ops(elem.attr("d").unwrap_or(""));
                        assert!(
                            !ops.is_empty(),
                            "pack {} icon {:?} produced empty path ops",
                            pack.id,
                            icon
                        );
                        for op in ops {
                            match op {
                                PathOp::MoveTo(x, y) | PathOp::LineTo(x, y) => {
                                    assert!(x.is_finite() && y.is_finite());
                                }
                                PathOp::CurveTo(x1, y1, x2, y2, x, y) => {
                                    assert!(
                                        x1.is_finite()
                                            && y1.is_finite()
                                            && x2.is_finite()
                                            && y2.is_finite()
                                            && x.is_finite()
                                            && y.is_finite()
                                    );
                                }
                                PathOp::Close => {}
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn rgba_hex_parser_handles_6_and_3_digit_hex() {
        let fb = Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        };
        let c = Rgba::from_hex("#ea5829", fb);
        assert!((c.r - 234.0 / 255.0).abs() < 1e-6);
        assert!((c.g - 88.0 / 255.0).abs() < 1e-6);
        assert!((c.b - 41.0 / 255.0).abs() < 1e-6);
        let w = Rgba::from_hex("#fff", fb);
        assert!((w.r - 1.0).abs() < 1e-6 && (w.g - 1.0).abs() < 1e-6 && (w.b - 1.0).abs() < 1e-6);
    }
}

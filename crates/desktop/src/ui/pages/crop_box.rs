//! Shared editor-style crop selection box for "Recortar novo botão".
//!
//! Features:
//! - 35% dimmed area outside selection.
//! - 1px dashed border with dark backing and slow marching-ants animation.
//! - 8 short guide handles (4 L-shaped corners + 4 midpoint bars, hidden when box < 40px).
//! - Resize only on those 8 guides; drag anywhere inside to move; drag outside for new selection.
//! - `Shift` keeps aspect ratio (or square on new); `Alt` resizes from center.
//! - 4× magnifier (lupa) while dragging.
//! - Small-selection warning (`< 8px`) rendered on the box itself in yellow.

use autoclick_vision::image_io::BgrImage;
use gpui_kit::{
    Bounds, CursorStyle, Div, ParentElement as _, Styled as _, Window, canvas, div, fill, point,
    px, rgb, rgba, size,
};
use std::sync::Arc;
use std::time::Instant;

pub const SMALL_BOX_THRESHOLD_PX: f32 = 40.0;
pub const MIN_WARN_SIZE_PX: i64 = 8;
pub const MIN_CROP_SIZE_PX: i64 = 2;
pub const HANDLE_HIT_HALF_PX: f32 = 7.0;
pub const CORNER_ARM_LEN: f32 = 12.0;
pub const SIDE_BAR_LEN: f32 = 20.0;
pub const MARCH_DASH: f32 = 4.0;
pub const MARCH_GAP: f32 = 3.0;
pub const MARCH_PERIOD: f32 = MARCH_DASH + MARCH_GAP;
pub const MARCH_SPEED_PX_PER_SEC: f32 = 18.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CropHandle {
    NW,
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
}

impl CropHandle {
    pub const CORNERS: [CropHandle; 4] = [
        CropHandle::NW,
        CropHandle::NE,
        CropHandle::SE,
        CropHandle::SW,
    ];
    pub const SIDES: [CropHandle; 4] = [CropHandle::N, CropHandle::E, CropHandle::S, CropHandle::W];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CropHit {
    Handle(CropHandle),
    Inside,
    Outside,
}

#[derive(Debug, Clone, Copy)]
pub enum CropDrag {
    New {
        start: (f32, f32),
    },
    Move {
        grab: (f32, f32),
        orig: (i64, i64, i64, i64),
    },
    Resize {
        handle: CropHandle,
        orig: (i64, i64, i64, i64),
    },
}

pub struct CropEditorState {
    pub rect: Option<(i64, i64, i64, i64)>,
    pub drag: Option<CropDrag>,
    pub hover: Option<CropHit>,
    pub pointer_img: Option<(f32, f32)>,
    pub source_bgr: Option<Arc<BgrImage>>,
    pub anim_start: Instant,
}

impl Default for CropEditorState {
    fn default() -> Self {
        Self::new()
    }
}

impl CropEditorState {
    #[must_use]
    pub fn new() -> Self {
        Self {
            rect: None,
            drag: None,
            hover: None,
            pointer_img: None,
            source_bgr: None,
            anim_start: Instant::now(),
        }
    }

    pub fn reset(&mut self) {
        self.rect = None;
        self.drag = None;
        self.hover = None;
        self.pointer_img = None;
        self.anim_start = Instant::now();
    }

    pub fn cancel_drag(&mut self) {
        self.drag = None;
    }

    #[must_use]
    pub fn march_phase(&self) -> f32 {
        (self.anim_start.elapsed().as_secs_f32() * MARCH_SPEED_PX_PER_SEC) % MARCH_PERIOD
    }

    #[must_use]
    pub fn active_handle(&self) -> Option<CropHandle> {
        match self.drag {
            Some(CropDrag::Resize { handle, .. }) => Some(handle),
            _ => match self.hover {
                Some(CropHit::Handle(h)) => Some(h),
                _ => None,
            },
        }
    }

    #[must_use]
    pub fn cursor(&self, locked: bool) -> CursorStyle {
        if locked {
            return CursorStyle::Arrow;
        }
        match self.drag {
            Some(CropDrag::Move { .. }) => CursorStyle::ClosedHand,
            Some(CropDrag::Resize { handle, .. }) => cursor_for_handle(handle),
            Some(CropDrag::New { .. }) => CursorStyle::Crosshair,
            None => cursor_for_hit(self.hover),
        }
    }
}

#[must_use]
pub fn cursor_for_handle(h: CropHandle) -> CursorStyle {
    match h {
        CropHandle::NW | CropHandle::SE => CursorStyle::ResizeUpLeftDownRight,
        CropHandle::NE | CropHandle::SW => CursorStyle::ResizeUpRightDownLeft,
        CropHandle::E | CropHandle::W => CursorStyle::ResizeLeftRight,
        CropHandle::N | CropHandle::S => CursorStyle::ResizeUpDown,
    }
}

#[must_use]
pub fn cursor_for_hit(hit: Option<CropHit>) -> CursorStyle {
    match hit {
        Some(CropHit::Handle(h)) => cursor_for_handle(h),
        Some(CropHit::Inside) => CursorStyle::OpenHand,
        Some(CropHit::Outside) | None => CursorStyle::Crosshair,
    }
}

#[must_use]
pub fn handle_visible(handle: CropHandle, box_w: f32, box_h: f32) -> bool {
    match handle {
        CropHandle::NW | CropHandle::NE | CropHandle::SE | CropHandle::SW => true,
        CropHandle::N | CropHandle::S => box_w >= SMALL_BOX_THRESHOLD_PX,
        CropHandle::E | CropHandle::W => box_h >= SMALL_BOX_THRESHOLD_PX,
    }
}

fn handle_center(handle: CropHandle, r: (f32, f32, f32, f32)) -> (f32, f32) {
    let (x, y, w, h) = r;
    match handle {
        CropHandle::NW => (x, y),
        CropHandle::N => (x + w * 0.5, y),
        CropHandle::NE => (x + w, y),
        CropHandle::E => (x + w, y + h * 0.5),
        CropHandle::SE => (x + w, y + h),
        CropHandle::S => (x + w * 0.5, y + h),
        CropHandle::SW => (x, y + h),
        CropHandle::W => (x, y + h * 0.5),
    }
}

/// Hit-tests `pos` (in screen pixels relative to image origin) against `rect_screen`.
/// Corners have priority over side midpoints; hit target is 14×14px around each guide.
#[must_use]
pub fn hit_test(pos: (f32, f32), rect_screen: (f32, f32, f32, f32)) -> CropHit {
    let (px, py) = pos;
    let (rx, ry, rw, rh) = rect_screen;

    for h in CropHandle::CORNERS {
        let (hx, hy) = handle_center(h, rect_screen);
        if (px - hx).abs() <= HANDLE_HIT_HALF_PX && (py - hy).abs() <= HANDLE_HIT_HALF_PX {
            return CropHit::Handle(h);
        }
    }
    for h in CropHandle::SIDES {
        if !handle_visible(h, rw, rh) {
            continue;
        }
        let (hx, hy) = handle_center(h, rect_screen);
        if (px - hx).abs() <= HANDLE_HIT_HALF_PX && (py - hy).abs() <= HANDLE_HIT_HALF_PX {
            return CropHit::Handle(h);
        }
    }
    if px >= rx && px <= rx + rw && py >= ry && py <= ry + rh {
        CropHit::Inside
    } else {
        CropHit::Outside
    }
}

#[must_use]
pub fn clamp_rect(x: i64, y: i64, w: i64, h: i64, img_w: i64, img_h: i64) -> (i64, i64, i64, i64) {
    let iw = img_w.max(MIN_CROP_SIZE_PX);
    let ih = img_h.max(MIN_CROP_SIZE_PX);
    let cw = w.clamp(MIN_CROP_SIZE_PX, iw);
    let ch = h.clamp(MIN_CROP_SIZE_PX, ih);
    let cx = x.clamp(0, (iw - cw).max(0));
    let cy = y.clamp(0, (ih - ch).max(0));
    (cx, cy, cw, ch)
}

#[must_use]
pub fn apply_move(
    orig: (i64, i64, i64, i64),
    dx: f32,
    dy: f32,
    img_w: i64,
    img_h: i64,
) -> (i64, i64, i64, i64) {
    let (ox, oy, ow, oh) = orig;
    let nx = (ox as f32 + dx).round() as i64;
    let ny = (oy as f32 + dy).round() as i64;
    let cx = nx.clamp(0, (img_w - ow).max(0));
    let cy = ny.clamp(0, (img_h - oh).max(0));
    (cx, cy, ow, oh)
}

#[must_use]
pub fn apply_nudge(
    orig: (i64, i64, i64, i64),
    dx: i64,
    dy: i64,
    img_w: i64,
    img_h: i64,
) -> (i64, i64, i64, i64) {
    apply_move(orig, dx as f32, dy as f32, img_w, img_h)
}

#[must_use]
pub fn apply_new(
    start: (f32, f32),
    cur: (f32, f32),
    shift_square: bool,
    alt_center: bool,
    img_w: i64,
    img_h: i64,
) -> (i64, i64, i64, i64) {
    let (sx, sy) = start;
    let (mut ex, mut ey) = cur;
    let fw = img_w as f32;
    let fh = img_h as f32;

    if shift_square {
        let dx = ex - sx;
        let dy = ey - sy;
        let side = dx.abs().max(dy.abs());
        ex = sx + side * if dx < 0.0 { -1.0 } else { 1.0 };
        ey = sy + side * if dy < 0.0 { -1.0 } else { 1.0 };
    }

    let (x0, y0, x1, y1) = if alt_center {
        let hw = (ex - sx).abs();
        let hh = (ey - sy).abs();
        (sx - hw, sy - hh, sx + hw, sy + hh)
    } else {
        (sx.min(ex), sy.min(ey), sx.max(ex), sy.max(ey))
    };

    let ix0 = x0.clamp(0.0, fw).round() as i64;
    let iy0 = y0.clamp(0.0, fh).round() as i64;
    let ix1 = x1.clamp(0.0, fw).round() as i64;
    let iy1 = y1.clamp(0.0, fh).round() as i64;
    let w = (ix1 - ix0).max(0);
    let h = (iy1 - iy0).max(0);
    (ix0, iy0, w, h)
}

#[must_use]
pub fn apply_resize(
    orig: (i64, i64, i64, i64),
    handle: CropHandle,
    cur: (f32, f32),
    shift_aspect: bool,
    alt_center: bool,
    img_w: i64,
    img_h: i64,
) -> (i64, i64, i64, i64) {
    let fw = img_w.max(MIN_CROP_SIZE_PX) as f32;
    let fh = img_h.max(MIN_CROP_SIZE_PX) as f32;
    let (ox, oy, ow, oh) = orig;
    let o_l = ox as f32;
    let o_t = oy as f32;
    let o_r = (ox + ow) as f32;
    let o_b = (oy + oh) as f32;
    let cx = (o_l + o_r) * 0.5;
    let cy = (o_t + o_b) * 0.5;
    let aspect = if oh > 0 { ow as f32 / oh as f32 } else { 1.0 };

    let ex = cur.0.clamp(0.0, fw);
    let ey = cur.1.clamp(0.0, fh);

    let moves_l = matches!(handle, CropHandle::NW | CropHandle::W | CropHandle::SW);
    let moves_r = matches!(handle, CropHandle::NE | CropHandle::E | CropHandle::SE);
    let moves_t = matches!(handle, CropHandle::NW | CropHandle::N | CropHandle::NE);
    let moves_b = matches!(handle, CropHandle::SW | CropHandle::S | CropHandle::SE);

    let (mut l, mut t, mut r, mut b) = (o_l, o_t, o_r, o_b);

    if alt_center {
        if moves_l || moves_r {
            let hw = (ex - cx).abs();
            l = cx - hw;
            r = cx + hw;
        }
        if moves_t || moves_b {
            let hh = (ey - cy).abs();
            t = cy - hh;
            b = cy + hh;
        }
    } else {
        if moves_l {
            l = ex;
        }
        if moves_r {
            r = ex;
        }
        if moves_t {
            t = ey;
        }
        if moves_b {
            b = ey;
        }
    }

    if shift_aspect && aspect > 0.0 && ow > 0 && oh > 0 {
        let is_corner = (moves_l || moves_r) && (moves_t || moves_b);
        let cur_w = (r - l).abs();
        let cur_h = (b - t).abs();
        if is_corner {
            let target_w = cur_w.max(cur_h * aspect);
            let target_h = target_w / aspect;
            if alt_center {
                l = cx - target_w * 0.5;
                r = cx + target_w * 0.5;
                t = cy - target_h * 0.5;
                b = cy + target_h * 0.5;
            } else {
                if moves_l {
                    let sign = if r - l < 0.0 { -1.0 } else { 1.0 };
                    l = r - target_w * sign;
                } else {
                    let sign = if r - l < 0.0 { -1.0 } else { 1.0 };
                    r = l + target_w * sign;
                }
                if moves_t {
                    let sign = if b - t < 0.0 { -1.0 } else { 1.0 };
                    t = b - target_h * sign;
                } else {
                    let sign = if b - t < 0.0 { -1.0 } else { 1.0 };
                    b = t + target_h * sign;
                }
            }
        } else if moves_l || moves_r {
            let target_h = cur_w / aspect;
            t = cy - target_h * 0.5;
            b = cy + target_h * 0.5;
        } else if moves_t || moves_b {
            let target_w = cur_h * aspect;
            l = cx - target_w * 0.5;
            r = cx + target_w * 0.5;
        }
    }

    let x0 = l.min(r).clamp(0.0, fw).round() as i64;
    let y0 = t.min(b).clamp(0.0, fh).round() as i64;
    let x1 = l.max(r).clamp(0.0, fw).round() as i64;
    let y1 = t.max(b).clamp(0.0, fh).round() as i64;

    let mut nw = x1 - x0;
    let mut nh = y1 - y0;
    let mut nx = x0;
    let mut ny = y0;
    if nw < MIN_CROP_SIZE_PX {
        nw = MIN_CROP_SIZE_PX;
        if nx + nw > img_w {
            nx = (img_w - nw).max(0);
        }
    }
    if nh < MIN_CROP_SIZE_PX {
        nh = MIN_CROP_SIZE_PX;
        if ny + nh > img_h {
            ny = (img_h - nh).max(0);
        }
    }
    (nx, ny, nw, nh)
}

fn paint_rect(window: &mut Window, x: f32, y: f32, w: f32, h: f32, color: gpui_kit::Hsla) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    window.paint_quad(fill(
        Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
        color,
    ));
}

fn paint_dashed_h(
    window: &mut Window,
    x0: f32,
    x1: f32,
    y: f32,
    phase: f32,
    reverse: bool,
    color: gpui_kit::Hsla,
) {
    let len = x1 - x0;
    if len <= 0.0 {
        return;
    }
    let mut t = -MARCH_PERIOD + if reverse { MARCH_PERIOD - phase } else { phase };
    while t < len {
        let s = (t).max(0.0);
        let e = (t + MARCH_DASH).min(len);
        if e > s {
            paint_rect(window, x0 + s, y, e - s, 1.0, color);
        }
        t += MARCH_PERIOD;
    }
}

fn paint_dashed_v(
    window: &mut Window,
    x: f32,
    y0: f32,
    y1: f32,
    phase: f32,
    reverse: bool,
    color: gpui_kit::Hsla,
) {
    let len = y1 - y0;
    if len <= 0.0 {
        return;
    }
    let mut t = -MARCH_PERIOD + if reverse { MARCH_PERIOD - phase } else { phase };
    while t < len {
        let s = (t).max(0.0);
        let e = (t + MARCH_DASH).min(len);
        if e > s {
            paint_rect(window, x, y0 + s, 1.0, e - s, color);
        }
        t += MARCH_PERIOD;
    }
}

/// Renders the dimmed overlay, 1px marching-ants dashed border, 8 short guides,
/// dimension badge (with small-size warning), and optional 4× magnifier while dragging.
#[allow(clippy::too_many_arguments)]
pub fn render_crop_overlay(
    crop: &CropEditorState,
    box_w: f32,
    box_h: f32,
    scale: f32,
) -> Option<Div> {
    let (rx, ry, r_w, r_h) = crop.rect?;
    if r_w <= 0 && r_h <= 0 {
        return None;
    }
    let sx = (rx as f32 * scale).clamp(0.0, box_w);
    let sy = (ry as f32 * scale).clamp(0.0, box_h);
    let sw = (r_w as f32 * scale).max(2.0).min((box_w - sx).max(2.0));
    let sh = (r_h as f32 * scale).max(2.0).min((box_h - sy).max(2.0));
    let too_small = r_w < MIN_WARN_SIZE_PX || r_h < MIN_WARN_SIZE_PX;
    let active_h = crop.active_handle();
    let phase = crop.march_phase();
    let dragging = crop.drag.is_some();

    let dim_color: gpui_kit::Hsla = rgba(0x0000_0059).into(); // 35%
    let backing_color: gpui_kit::Hsla = rgba(0x0000_0099).into(); // 60%
    let line_color: gpui_kit::Hsla = if too_small {
        rgb(0xf2b441).into()
    } else {
        rgb(0xffffff).into()
    };

    let overlay_canvas = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            let x = ox + sx;
            let y = oy + sy;
            let w = sw;
            let h = sh;
            let right = x + w;
            let bottom = y + h;

            // 1. 4 dim strips outside selection
            paint_rect(window, ox, oy, box_w, sy, dim_color);
            paint_rect(
                window,
                ox,
                bottom,
                box_w,
                (box_h - sy - h).max(0.0),
                dim_color,
            );
            paint_rect(window, ox, y, sx, h, dim_color);
            paint_rect(window, right, y, (box_w - sx - w).max(0.0), h, dim_color);

            // 2. 1px dark backing + marching-ants dashed border
            paint_rect(window, x, y, w, 1.0, backing_color);
            paint_rect(window, x, bottom - 1.0, w, 1.0, backing_color);
            paint_rect(window, x, y, 1.0, h, backing_color);
            paint_rect(window, right - 1.0, y, 1.0, h, backing_color);

            paint_dashed_h(window, x, right, y, phase, false, line_color);
            paint_dashed_v(window, right - 1.0, y, bottom, phase, false, line_color);
            paint_dashed_h(window, x, right, bottom - 1.0, phase, true, line_color);
            paint_dashed_v(window, x, y, bottom, phase, true, line_color);

            // 3. 8 short guide handles (dark outline behind white/yellow bar)
            let arm_w = CORNER_ARM_LEN.min((w * 0.5 - 1.0).max(4.0));
            let arm_h = CORNER_ARM_LEN.min((h * 0.5 - 1.0).max(4.0));

            let draw_corner =
                |window: &mut Window, handle: CropHandle, cx: f32, cy: f32, dx: f32, dy: f32| {
                    let thick = if active_h == Some(handle) { 4.0 } else { 3.0 };
                    let half = thick * 0.5;
                    let hx = if dx > 0.0 { cx - 1.0 } else { cx - arm_w + 1.0 };
                    let hy = cy - half;
                    let vx = cx - half;
                    let vy = if dy > 0.0 { cy - 1.0 } else { cy - arm_h + 1.0 };
                    // Dark outline (1px around)
                    paint_rect(
                        window,
                        hx - 1.0,
                        hy - 1.0,
                        arm_w + 2.0,
                        thick + 2.0,
                        backing_color,
                    );
                    paint_rect(
                        window,
                        vx - 1.0,
                        vy - 1.0,
                        thick + 2.0,
                        arm_h + 2.0,
                        backing_color,
                    );
                    // Inner guide
                    paint_rect(window, hx, hy, arm_w, thick, line_color);
                    paint_rect(window, vx, vy, thick, arm_h, line_color);
                };

            draw_corner(window, CropHandle::NW, x, y, 1.0, 1.0);
            draw_corner(window, CropHandle::NE, right, y, -1.0, 1.0);
            draw_corner(window, CropHandle::SW, x, bottom, 1.0, -1.0);
            draw_corner(window, CropHandle::SE, right, bottom, -1.0, -1.0);

            if handle_visible(CropHandle::N, w, h) {
                let half_bar = SIDE_BAR_LEN * 0.5;
                let mx = x + w * 0.5;
                let thick_n = if active_h == Some(CropHandle::N) {
                    4.0
                } else {
                    3.0
                };
                let thick_s = if active_h == Some(CropHandle::S) {
                    4.0
                } else {
                    3.0
                };
                paint_rect(
                    window,
                    mx - half_bar - 1.0,
                    y - thick_n * 0.5 - 1.0,
                    SIDE_BAR_LEN + 2.0,
                    thick_n + 2.0,
                    backing_color,
                );
                paint_rect(
                    window,
                    mx - half_bar,
                    y - thick_n * 0.5,
                    SIDE_BAR_LEN,
                    thick_n,
                    line_color,
                );
                paint_rect(
                    window,
                    mx - half_bar - 1.0,
                    bottom - thick_s * 0.5 - 1.0,
                    SIDE_BAR_LEN + 2.0,
                    thick_s + 2.0,
                    backing_color,
                );
                paint_rect(
                    window,
                    mx - half_bar,
                    bottom - thick_s * 0.5,
                    SIDE_BAR_LEN,
                    thick_s,
                    line_color,
                );
            }
            if handle_visible(CropHandle::E, w, h) {
                let half_bar = SIDE_BAR_LEN * 0.5;
                let my = y + h * 0.5;
                let thick_w = if active_h == Some(CropHandle::W) {
                    4.0
                } else {
                    3.0
                };
                let thick_e = if active_h == Some(CropHandle::E) {
                    4.0
                } else {
                    3.0
                };
                paint_rect(
                    window,
                    x - thick_w * 0.5 - 1.0,
                    my - half_bar - 1.0,
                    thick_w + 2.0,
                    SIDE_BAR_LEN + 2.0,
                    backing_color,
                );
                paint_rect(
                    window,
                    x - thick_w * 0.5,
                    my - half_bar,
                    thick_w,
                    SIDE_BAR_LEN,
                    line_color,
                );
                paint_rect(
                    window,
                    right - thick_e * 0.5 - 1.0,
                    my - half_bar - 1.0,
                    thick_e + 2.0,
                    SIDE_BAR_LEN + 2.0,
                    backing_color,
                );
                paint_rect(
                    window,
                    right - thick_e * 0.5,
                    my - half_bar,
                    thick_e,
                    SIDE_BAR_LEN,
                    line_color,
                );
            }

            // No unconditional `request_animation_frame()` here: marching ants is throttled
            // to ~15 FPS by the owning modal's timer task.
        },
    )
    .size_full();

    // Dimension badge (below box, or above if near bottom edge)
    let badge_text = if too_small {
        format!("⚠ {r_w} × {r_h} px (pequeno)")
    } else {
        format!("{r_w} × {r_h} px")
    };
    let badge_y = if sy + sh + 26.0 <= box_h {
        sy + sh + 6.0
    } else {
        (sy - 24.0).max(4.0)
    };
    let badge_x = sx.clamp(4.0, (box_w - 130.0).max(4.0));
    let badge = div()
        .absolute()
        .left(px(badge_x))
        .top(px(badge_y))
        .px(px(6.0))
        .py(px(2.0))
        .bg(rgba(0x0000_00b8))
        .border_1()
        .border_color(if too_small {
            rgb(0xf2b441)
        } else {
            rgba(0xffff_ff44)
        })
        .text_size(px(11.0))
        .text_color(if too_small {
            rgb(0xf2b441)
        } else {
            rgb(0xffffff)
        })
        .whitespace_nowrap()
        .child(badge_text);

    let mut root = div()
        .absolute()
        .inset_0()
        .child(overlay_canvas)
        .child(badge);

    // 4× Magnifier (lupa) rendered directly via `paint_quad` (0 RenderImage / GPU atlas churn!)
    if dragging && let (Some((px_img, py_img)), Some(bgr)) = (crop.pointer_img, &crop.source_bgr) {
        const HALF_PX: i64 = 12;
        const CELL: f32 = 4.0;
        const SIDE: usize = (HALF_PX * 2 + 1) as usize;
        let mag_size = SIDE as f32 * CELL;
        let ix = px_img.round() as i64;
        let iy = py_img.round() as i64;
        let cursor_sx = px_img * scale;
        let cursor_sy = py_img * scale;
        let mx = if cursor_sx + 20.0 + mag_size <= box_w {
            cursor_sx + 20.0
        } else {
            (cursor_sx - 20.0 - mag_size).max(4.0)
        };
        let my = if cursor_sy + 20.0 + mag_size + 18.0 <= box_h {
            cursor_sy + 20.0
        } else {
            (cursor_sy - 20.0 - mag_size - 18.0).max(4.0)
        };
        let bgr_arc = Arc::clone(bgr);
        let mag_canvas = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let ox = f32::from(bounds.origin.x);
                let oy = f32::from(bounds.origin.y);
                let iw = bgr_arc.w as i64;
                let ih = bgr_arc.h as i64;
                for dy in 0..SIDE {
                    let sy_p = iy - HALF_PX + dy as i64;
                    for dx in 0..SIDE {
                        let sx_p = ix - HALF_PX + dx as i64;
                        let color: gpui_kit::Hsla =
                            if sx_p >= 0 && sx_p < iw && sy_p >= 0 && sy_p < ih {
                                let idx = (sy_p as usize * bgr_arc.w + sx_p as usize) * 3;
                                let r = u32::from(bgr_arc.bgr[idx + 2]);
                                let g = u32::from(bgr_arc.bgr[idx + 1]);
                                let b = u32::from(bgr_arc.bgr[idx]);
                                rgb((r << 16) | (g << 8) | b).into()
                            } else {
                                rgb(0x18181c).into()
                            };
                        paint_rect(
                            window,
                            ox + dx as f32 * CELL,
                            oy + dy as f32 * CELL,
                            CELL,
                            CELL,
                            color,
                        );
                    }
                }
                let cross: gpui_kit::Hsla = rgba(0xff3b_30cc).into();
                paint_rect(window, ox, oy + mag_size * 0.5, mag_size, 1.0, cross);
                paint_rect(window, ox + mag_size * 0.5, oy, 1.0, mag_size, cross);
            },
        )
        .w(px(mag_size))
        .h(px(mag_size));

        let lupa = div()
            .absolute()
            .left(px(mx))
            .top(px(my))
            .flex()
            .flex_col()
            .bg(rgba(0x0d10_17e6))
            .border_1()
            .border_color(rgba(0xffff_ff88))
            .child(mag_canvas)
            .child(
                div()
                    .px(px(4.0))
                    .py(px(1.0))
                    .text_size(px(10.0))
                    .text_color(rgb(0xffffff))
                    .whitespace_nowrap()
                    .child(format!("{ix}, {iy} px · 4×")),
            );
        root = root.child(lupa);
    }

    Some(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_test_corners_sides_inside_outside() {
        let r = (100.0, 100.0, 100.0, 80.0);
        assert_eq!(hit_test((100.0, 100.0), r), CropHit::Handle(CropHandle::NW));
        assert_eq!(hit_test((200.0, 100.0), r), CropHit::Handle(CropHandle::NE));
        assert_eq!(hit_test((100.0, 180.0), r), CropHit::Handle(CropHandle::SW));
        assert_eq!(hit_test((200.0, 180.0), r), CropHit::Handle(CropHandle::SE));
        assert_eq!(hit_test((150.0, 100.0), r), CropHit::Handle(CropHandle::N));
        assert_eq!(hit_test((150.0, 180.0), r), CropHit::Handle(CropHandle::S));
        assert_eq!(hit_test((100.0, 140.0), r), CropHit::Handle(CropHandle::W));
        assert_eq!(hit_test((200.0, 140.0), r), CropHit::Handle(CropHandle::E));
        assert_eq!(hit_test((150.0, 140.0), r), CropHit::Inside);
        assert_eq!(hit_test((10.0, 10.0), r), CropHit::Outside);
    }

    #[test]
    fn small_box_hides_side_handles() {
        let r = (50.0, 50.0, 20.0, 20.0);
        assert!(!handle_visible(CropHandle::N, 20.0, 20.0));
        assert!(!handle_visible(CropHandle::E, 20.0, 20.0));
        assert!(handle_visible(CropHandle::NW, 20.0, 20.0));
        assert_eq!(hit_test((60.0, 50.0), r), CropHit::Inside);
    }

    #[test]
    fn move_clamps_to_image_bounds() {
        assert_eq!(
            apply_move((10, 10, 50, 40), -100.0, -100.0, 200, 150),
            (0, 0, 50, 40)
        );
        assert_eq!(
            apply_move((10, 10, 50, 40), 500.0, 500.0, 200, 150),
            (150, 110, 50, 40)
        );
    }

    #[test]
    fn resize_flips_when_crossing_opposite_edge() {
        let r = apply_resize(
            (100, 100, 50, 50),
            CropHandle::E,
            (60.0, 125.0),
            false,
            false,
            400,
            400,
        );
        assert_eq!(r, (60, 100, 40, 50));
    }

    #[test]
    fn resize_alt_from_center() {
        let r = apply_resize(
            (100, 100, 40, 40),
            CropHandle::E,
            (160.0, 120.0),
            false,
            true,
            400,
            400,
        );
        assert_eq!(r, (80, 100, 80, 40));
    }

    #[test]
    fn resize_shift_keeps_aspect_ratio() {
        let r = apply_resize(
            (100, 100, 100, 50),
            CropHandle::SE,
            (300.0, 160.0),
            true,
            false,
            500,
            500,
        );
        assert_eq!(r.2, 200);
        assert_eq!(r.3, 100);
    }

    #[test]
    fn nudge_moves_and_clamps() {
        assert_eq!(
            apply_nudge((10, 10, 20, 20), 1, -1, 100, 100),
            (11, 9, 20, 20)
        );
        assert_eq!(
            apply_nudge((0, 0, 20, 20), -10, -10, 100, 100),
            (0, 0, 20, 20)
        );
    }
}

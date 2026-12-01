//! Triple screens (ours): three like monitors side by side, the side ones turned towards the player, each drawn as
//! its own view from one eye (`viewer --triple`).
//!
//! The eye looks down the centre screen's middle. Each side screen hinges on the centre's outer frame edge, turned
//! towards the player by the side angle; its image starts past its own frame. A screen's view looks along its normal
//! and is off axis: its image's edges as tangents in its own frame ([`Screen`]), so the scene runs on across the
//! frames as a window frame would cut it. The field of view the cameras set is the centre screen's: it places the
//! eye at the distance that sees the centre image at that angle, and the side screens follow at their angle and
//! frame ([`Rig::screens`]). At the seat's own distance's field of view ([`Rig::true_fov`]) the screens show the
//! world at its true size.
//!
//! A curved panel ([`Curved`], `viewer --curved`) is drawn as one flat view remapped onto its cylinder by the warp
//! pass (`crate::curved`): the field of view the cameras set is the whole panel's edge-to-edge angle, and the pure
//! geometry here ([`curved_alpha`], [`curved_centre_depth`], [`curved_half_tangents`], [`curved_sample`],
//! [`curved_flat_size`]) maps each window pixel onto the arc and sizes the flat view.

use crate::coords;
use glam::{Mat4, Quat, Vec3};

/// Millimetres per inch.
const INCH: f32 = 25.4;
/// The largest side angle taken, degrees: the side screens at right angles to the centre one.
pub const MAX_ANGLE: f32 = 90.0;

/// The views a frame is drawn as: three like screens, or a curved panel's three segments.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Screens {
    Triple(Rig),
    Curved(Curved),
}

impl Screens {
    /// The frame's views at horizontal field of view `fov` (radians) for screens `aspect` wide per high: a triple
    /// rig's left, centre and right, or a curved panel's one flat view covering the whole panel
    /// ([`Curved::flat_screen`]; the warp pass maps it onto the arc).
    pub fn screens(&self, fov: f32, aspect: f32) -> Vec<Screen> {
        match self {
            Screens::Triple(rig) => rig.screens(fov, aspect).to_vec(),
            Screens::Curved(panel) => vec![panel.flat_screen(fov, aspect)],
        }
    }
}

/// The players' setup: three like screens, the side ones turned in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rig {
    /// Each screen's diagonal, inches.
    pub diagonal: f32,
    /// The frame around each screen's image, millimetres: two of them part neighbouring images.
    pub bezel: f32,
    /// From the eye to the centre screen, centimetres.
    pub distance: f32,
    /// How far each side screen is turned towards the player from the centre screen's plane, degrees; `None` turns
    /// them to face the eye ([`Rig::side_angle`]).
    pub angle: Option<f32>,
}

/// One screen's view: turned `yaw` radians to the right of the centre one, its image's edges as tangents of the angle
/// off its own axis (right and up positive).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub yaw: f32,
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    pub top: f32,
}

impl Rig {
    /// Parses `viewer --triple`'s `DIAGONAL,BEZEL,DISTANCE[,ANGLE]`: inches, millimetres, centimetres and degrees
    /// (`auto` or left out: facing the eye).
    pub fn parse(text: &str) -> Option<Rig> {
        let mut parts = text.split(',').map(str::trim);
        let mut number = || parts.next().and_then(|p| p.parse::<f32>().ok()).filter(|v| v.is_finite());
        let (diagonal, bezel, distance) = (number()?, number()?, number()?);
        let angle = match parts.next() {
            None | Some("auto") => None,
            Some(degrees) => Some(degrees.parse::<f32>().ok().filter(|a| (0.0..=MAX_ANGLE).contains(a))?),
        };
        let rig = Rig { diagonal, bezel, distance, angle };
        (parts.next().is_none() && diagonal > 0.0 && bezel >= 0.0 && distance > 0.0).then_some(rig)
    }

    /// `viewer --triple`'s text for the rig ([`Rig::parse`]).
    pub fn arg(&self) -> String {
        let angle = self.angle.map_or_else(|| "auto".to_owned(), |a| a.to_string());
        format!("{},{},{},{angle}", self.diagonal, self.bezel, self.distance)
    }

    /// Each screen's image width, millimetres, for screens `aspect` wide per high.
    pub fn width(&self, aspect: f32) -> f32 {
        width(self.diagonal, aspect)
    }

    /// The side screens' turn towards the player, radians: the rig's, or the one that faces their images' middles at
    /// the eye (`tan(angle / 2)` is the half image and frame over the distance).
    pub fn side_angle(&self, aspect: f32) -> f32 {
        match self.angle {
            Some(degrees) => degrees.clamp(0.0, MAX_ANGLE).to_radians(),
            None => 2.0 * ((self.width(aspect) * 0.5 + self.bezel) / (self.distance * 10.0)).atan(),
        }
    }

    /// The centre screen's horizontal field of view at the rig's distance, radians: the one that shows the world at
    /// its true size.
    pub fn true_fov(&self, aspect: f32) -> f32 {
        2.0 * (self.width(aspect) * 0.5 / (self.distance * 10.0)).atan()
    }

    /// The left, centre and right screens' views when the centre one shows horizontal field of view `fov` (radians)
    /// on screens `aspect` wide per high.
    pub fn screens(&self, fov: f32, aspect: f32) -> [Screen; 3] {
        // In image widths: the eye's distance for `fov`, and the frame.
        let distance = 0.5 / (fov * 0.5).tan();
        let bezel = self.bezel / self.width(aspect);
        let half_height = 0.5 / aspect;
        let centre = Screen {
            yaw: 0.0,
            left: -0.5 / distance,
            right: 0.5 / distance,
            bottom: -half_height / distance,
            top: half_height / distance,
        };
        // The right screen hinges on the centre's outer frame edge, turned by `angle` towards the eye.
        let angle = self.side_angle(aspect);
        let (sin, cos) = angle.sin_cos();
        let hinge = 0.5 + bezel;
        let depth = hinge * sin + distance * cos;
        let across = hinge * cos - distance * sin + bezel;
        let right = Screen {
            yaw: angle,
            left: across / depth,
            right: (across + 1.0) / depth,
            bottom: -half_height / depth,
            top: half_height / depth,
        };
        let left = Screen { yaw: -angle, left: -right.right, right: -right.left, ..right };
        [left, centre, right]
    }
}

/// The width, millimetres, of an image `diagonal` inches across and `aspect` wide per high.
fn width(diagonal: f32, aspect: f32) -> f32 {
    diagonal * INCH * aspect / (1.0 + aspect * aspect).sqrt()
}

/// A curved panel (ours): one screen bent along a circle towards the player, drawn as one flat view remapped onto
/// its cylinder by the warp pass (`crate::curved`). All depths in millimetres, the eye at the origin looking down
/// +z, x right and y up: the panel's middle is ahead of the eye, its curve's centre behind it once the panel's
/// edge-to-edge angle is under 180 degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Curved {
    /// The image's diagonal, inches.
    pub diagonal: f32,
    /// The curve's radius, millimetres (1800R: 1800).
    pub radius: f32,
    /// From the eye to the panel's middle, centimetres.
    pub distance: f32,
}

impl Curved {
    /// Parses `viewer --curved`'s `DIAGONAL,RADIUS,DISTANCE`: inches, millimetres and centimetres. A panel whose
    /// diagonal is half the circle or more is refused: at some window shape it would span a half circle.
    pub fn parse(text: &str) -> Option<Curved> {
        let numbers: Option<Vec<f32>> =
            text.split(',').map(|p| p.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0)).collect();
        let [diagonal, radius, distance] = numbers?[..] else { return None };
        (diagonal * INCH < std::f32::consts::PI * radius).then_some(Curved { diagonal, radius, distance })
    }

    /// `viewer --curved`'s text for the panel ([`Curved::parse`]).
    pub fn arg(&self) -> String {
        format!("{},{},{}", self.diagonal, self.radius, self.distance)
    }

    /// The image's width along the arc, millimetres, for a panel `aspect` wide per high.
    pub fn width(&self, aspect: f32) -> f32 {
        width(self.diagonal, aspect)
    }

    /// The panel's one flat view at horizontal field of view `fov` (radians), the whole panel edge to edge, for a
    /// panel `aspect` wide per high: symmetric, its half-tangents covering the arc's edges
    /// ([`curved_half_tangents`]).
    pub fn flat_screen(&self, fov: f32, aspect: f32) -> Screen {
        let width = self.width(aspect);
        let alpha = curved_alpha(width, self.radius);
        let (tx, ty) = curved_half_tangents(fov, width / aspect, curved_edge_depth(self.radius, alpha, fov));
        Screen { yaw: 0.0, left: -tx, right: tx, bottom: -ty, top: ty }
    }

    /// The whole panel's horizontal field of view at the panel's distance, radians: the one that shows the world at
    /// its true size.
    pub fn true_fov(&self, aspect: f32) -> f32 {
        let half = self.width(aspect) / (2.0 * self.radius);
        let depth = self.distance * 10.0 - self.radius * (1.0 - half.cos());
        2.0 * (self.radius * half.sin()).atan2(depth)
    }
}

/// Half the angle a curved panel's arc width `width` (mm) spans about its curve centre of `radius` (mm):
/// α = W / (2R).
///
/// The depths below run in `f64`: at R = 1e9 the arc is all but flat and `f32` still holds the angle, but the
/// centre depth cancels the radius against it there.
pub fn curved_alpha(width: f32, radius: f32) -> f32 {
    (0.5 * width as f64 / radius as f64) as f32
}

/// The curve centre's depth (mm) behind the eye when the whole panel shows horizontal field of view `fov` (radians):
/// c = R sin α / tan(F/2) − R cos α. At F = [`Curved::true_fov`] this is D − R with D the seat's
/// distance, so the eye-to-middle depth ([`curved_middle_depth`]) is D.
pub fn curved_centre_depth(radius: f32, alpha: f32, fov: f32) -> f32 {
    let (r, a, f) = (radius as f64, alpha as f64, fov as f64);
    (r * a.sin() / (0.5 * f).tan() - r * a.cos()) as f32
}

/// The eye-to-panel-middle depth (mm): Dv = c + R, worked out as R sin α / tan(F/2) + R(1 − cos α) so a
/// nearly flat panel keeps its millimetres (c + R in `f32` rounds the seat's distance away).
pub fn curved_middle_depth(radius: f32, alpha: f32, fov: f32) -> f32 {
    let (r, a, f) = (radius as f64, alpha as f64, fov as f64);
    (r * a.sin() / (0.5 * f).tan() + r * (1.0 - a.cos())) as f32
}

/// The panel's nearest column's depth (mm): its edges, c + R cos α = R sin α / tan(F/2), the exact form, which
/// needs the most vertical range ([`curved_half_tangents`]).
pub fn curved_edge_depth(radius: f32, alpha: f32, fov: f32) -> f32 {
    let (r, a, f) = (radius as f64, alpha as f64, fov as f64);
    (r * a.sin() / (0.5 * f).tan()) as f32
}

/// The flat view's half-tangents at horizontal field of view `fov` (radians) for a panel `height` (mm) high whose
/// nearest column is `edge_depth` (mm) ahead: tx = tan(F/2) across, ty = (H/2) / edge vertically.
pub fn curved_half_tangents(fov: f32, height: f32, edge_depth: f32) -> (f32, f32) {
    let (f, h, e) = (fov as f64, height as f64, edge_depth as f64);
    ((0.5 * f).tan() as f32, (0.5 * h / e) as f32)
}

/// Panel pixel (`u`, `v`) in [0, 1]² (`v` down) at eye-to-middle depth `middle` (mm, [`curved_middle_depth`]),
/// radius `radius` (mm), half-angle `alpha`, height `height` (mm) and flat half-tangents (`tx`, `ty`): the point
/// P = (R sin φ, y, Dv − R(1 − cos φ)) with φ = (2u − 1)α and y = (0.5 − v)H, its normalised device
/// coordinates (P.x/P.z / tx, P.y/P.z / ty) and its flat sample (0.5 + 0.5 ndc.x, 0.5 − 0.5 ndc.y). The depth is the
/// stable form of c + R cos φ (Dv = c + R): at R = 1e9 the `f32` centre depth has already rounded the seat's distance
/// away, while the middle depth holds its millimetres. The panel's edges land on ndc.x = ±1, its corners inside
/// [−1, 1]².
pub fn curved_sample(
    u: f32,
    v: f32,
    middle: f32,
    radius: f32,
    alpha: f32,
    height: f32,
    tx: f32,
    ty: f32,
) -> ([f32; 2], [f32; 2]) {
    let (u, v) = (u as f64, v as f64);
    let (m, r, a, h) = (middle as f64, radius as f64, alpha as f64, height as f64);
    let (tx, ty) = (tx as f64, ty as f64);
    let phi = (2.0 * u - 1.0) * a;
    let (x, y, z) = (r * phi.sin(), (0.5 - v) * h, m - r * (1.0 - phi.cos()));
    let ndc = [x / z / tx, y / z / ty];
    let uv = [0.5 + 0.5 * ndc[0], 0.5 - 0.5 * ndc[1]];
    ([ndc[0] as f32, ndc[1] as f32], [uv[0] as f32, uv[1] as f32])
}

/// The flat texture's size for an output of `output` pixels: Wf = ceil(Wp · Dv · tx / (Rα)) wide, so the
/// centre column maps 1:1, and Hf = ceil(Hp · Dv / edge) high, each within 1 to `max` (the device's maximum
/// texture dimension). `half_arc` is Rα (half the arc width), `middle` and `edge` the depths above.
pub fn curved_flat_size(
    output: (u32, u32),
    middle: f32,
    tx: f32,
    half_arc: f32,
    edge: f32,
    max: u32,
) -> (u32, u32) {
    let size = |pixels: u32, top: f64, bottom: f64| {
        let size = (f64::from(pixels) * top / bottom).ceil();
        (size.clamp(1.0, f64::from(max.max(1))) as u32).max(1)
    };
    let (middle, tx, half_arc, edge) = (middle as f64, tx as f64, half_arc as f64, edge as f64);
    let sane = [middle, tx, half_arc, edge].iter().all(|v| v.is_finite() && *v > 0.0);
    match sane {
        true => (
            size(output.0, middle * tx, half_arc),
            size(output.1, middle, edge),
        ),
        false => (output.0.clamp(1, max.max(1)), output.1.clamp(1, max.max(1))),
    }
}

impl Screen {
    /// The view-to-clip matrix: [`coords::off_axis`] with near plane `near`.
    pub fn projection(&self, near: f32) -> Mat4 {
        coords::off_axis(self.left, self.right, self.bottom, self.top, near)
    }

    /// `forward` turned by the screen's yaw about `up`.
    pub fn forward(&self, forward: Vec3, up: Vec3) -> Vec3 {
        Quat::from_axis_angle(up.normalize(), self.yaw) * forward
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: f32 = 16.0 / 9.0;

    fn rig() -> Rig {
        Rig { diagonal: 27.0, bezel: 10.0, distance: 70.0, angle: None }
    }

    #[test]
    fn parses_the_viewer_argument_and_writes_it_back() {
        assert_eq!(Rig::parse("27,10,70"), Some(rig()));
        assert_eq!(Rig::parse("27, 10, 70, auto"), Some(rig()));
        let turned = Rig { angle: Some(55.0), ..rig() };
        assert_eq!(Rig::parse("27,10,70,55"), Some(turned));
        assert_eq!(Rig::parse(&turned.arg()), Some(turned));
        assert_eq!(Rig::parse(&rig().arg()), Some(rig()));
        for bad in ["", "27,10", "27,10,70,91", "0,10,70", "27,-1,70", "27,10,0", "27,10,70,auto,1", "a,10,70"] {
            assert_eq!(Rig::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_27_inch_screen_at_70_cm_shows_about_46_degrees() {
        let width = rig().width(WIDE);
        assert!((width - 597.7).abs() < 0.1, "{width}");
        let fov = rig().true_fov(WIDE).to_degrees();
        assert!((fov - 46.2).abs() < 0.1, "{fov}");
    }

    #[test]
    fn the_centre_screen_is_the_single_view() {
        let fov = 60.0f32.to_radians();
        let [_, centre, _] = rig().screens(fov, WIDE);
        assert_eq!(centre.yaw, 0.0);
        let single = coords::perspective(fov, WIDE, coords::NEAR);
        let diff = (centre.projection(coords::NEAR) - single).abs().to_cols_array();
        assert!(diff.iter().all(|d| *d < 1e-5), "{diff:?}");
    }

    #[test]
    fn the_side_screens_face_the_eye_by_default_and_mirror_each_other() {
        let [left, centre, right] = rig().screens(rig().true_fov(WIDE), WIDE);
        // Facing the eye at the true field of view: the image's middle lies on the screen's axis.
        assert!((right.left + right.right).abs() < 1e-5, "{right:?}");
        assert_eq!((left.yaw, left.left, left.right), (-right.yaw, -right.right, -right.left));
        // Each side image is as wide as the centre one, at the same distance from the eye.
        assert!(((right.right - right.left) - (centre.right - centre.left)).abs() < 1e-5);
    }

    #[test]
    fn without_frames_or_angle_the_views_meet() {
        let flat = Rig { bezel: 0.0, angle: Some(0.0), ..rig() };
        let [left, centre, right] = flat.screens(50.0f32.to_radians(), WIDE);
        assert!((right.left - centre.right).abs() < 1e-6 && (left.right - centre.left).abs() < 1e-6);
        // Turned, the right screen's left edge is the centre's right edge seen from its own axis.
        let turned = Rig { bezel: 0.0, angle: Some(40.0), ..rig() };
        let [_, centre, right] = turned.screens(50.0f32.to_radians(), WIDE);
        let edge = centre.right.atan();
        assert!((right.yaw + right.left.atan() - edge).abs() < 1e-5);
    }

    #[test]
    fn the_frames_hide_a_wedge_between_the_views() {
        let [_, centre, right] = Rig { angle: Some(0.0), ..rig() }.screens(rig().true_fov(WIDE), WIDE);
        // Two 10 mm frames at 700 mm hide about 1.4 degrees.
        let gap = (right.left.atan() - centre.right.atan()).to_degrees();
        assert!((gap - 1.36).abs() < 0.05, "{gap}");
    }

    const ULTRAWIDE: f32 = 32.0 / 9.0;

    fn panel() -> Curved {
        Curved { diagonal: 49.0, radius: 1800.0, distance: 70.0 }
    }

    #[test]
    fn parses_the_curved_panel_and_refuses_a_half_circle() {
        assert_eq!(Curved::parse("49,1800,70"), Some(panel()));
        assert_eq!(Curved::parse(" 49, 1800 ,70"), Some(panel()));
        assert_eq!(Curved::parse(&panel().arg()), Some(panel()));
        // 49 inches is 1244.6 mm, half a circle of 396.2 mm radius.
        assert!(Curved::parse("49,397,70").is_some());
        for bad in ["", "49,1800", "49,1800,70,1", "0,1800,70", "49,0,70", "49,1800,-1", "49,396,70", "a,1800,70"] {
            assert_eq!(Curved::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_49_inch_1800r_panel_at_70_cm() {
        let close = |value: f32, expected: f32, what: &str| assert!((value - expected).abs() < 0.05, "{what} {value}");
        let panel = panel();
        close(panel.width(ULTRAWIDE), 1198.1, "arc width");
        close(curved_alpha(panel.width(ULTRAWIDE), panel.radius).to_degrees(), 19.07, "half-angle");
        let fov = panel.true_fov(ULTRAWIDE);
        close(fov.to_degrees(), 88.7, "true field of view");
        // At the true field of view the eye-to-middle depth is the seat's distance.
        let alpha = curved_alpha(panel.width(ULTRAWIDE), panel.radius);
        close(curved_middle_depth(panel.radius, alpha, fov), panel.distance * 10.0, "eye to middle");
        let flat = Rig { diagonal: 49.0, bezel: 0.0, distance: 70.0, angle: None };
        close(flat.true_fov(ULTRAWIDE).to_degrees(), 81.1, "flat");
    }

    /// The panel's warp parameters at `fov`: its middle depth, half-angle, height and half-tangents.
    fn warp(fov: f32) -> (f32, f32, f32, f32, f32) {
        let panel = panel();
        let width = panel.width(ULTRAWIDE);
        let alpha = curved_alpha(width, panel.radius);
        let edge = curved_edge_depth(panel.radius, alpha, fov);
        let (tx, ty) = curved_half_tangents(fov, width / ULTRAWIDE, edge);
        (curved_middle_depth(panel.radius, alpha, fov), alpha, width / ULTRAWIDE, tx, ty)
    }

    #[test]
    fn the_panel_edges_land_on_the_flat_view_edges() {
        for degrees in [30.0f32, 65.0, 88.7, 120.0] {
            let (middle, alpha, height, tx, ty) = warp(degrees.to_radians());
            // The edges sample ndc.x = ±1 at any height; the corners stay inside [−1, 1]².
            for v in [0.0, 0.25, 0.5, 0.75, 1.0] {
                for (u, edge) in [(0.0, -1.0), (1.0, 1.0)] {
                    let (ndc, _) = curved_sample(u, v, middle, panel().radius, alpha, height, tx, ty);
                    assert!((ndc[0] - edge).abs() < 1e-5, "{degrees} {u} {v}: {ndc:?}");
                    assert!(ndc[1].abs() <= 1.0 + 1e-5, "{degrees} {u} {v}: {ndc:?}");
                }
            }
        }
    }

    #[test]
    fn a_flat_panel_limit_is_the_identity() {
        // R = 1e9: all but flat, so the warp is the plain view and the flat texture its size.
        let flat = Curved { radius: 1.0e9, ..panel() };
        let width = flat.width(ULTRAWIDE);
        let alpha = curved_alpha(width, flat.radius);
        let fov = flat.true_fov(ULTRAWIDE);
        let middle = curved_middle_depth(flat.radius, alpha, fov);
        let edge = curved_edge_depth(flat.radius, alpha, fov);
        let (tx, ty) = curved_half_tangents(fov, width / ULTRAWIDE, edge);
        let (w, h) = (5120u32, 1440u32);
        let (wf, hf) = curved_flat_size((w, h), middle, tx, width * 0.5, edge, 16384);
        assert!((wf as i32 - w as i32).abs() <= 2, "{wf} x {hf}");
        assert!((hf as i32 - h as i32).abs() <= 2, "{wf} x {hf}");
        // Every sample within half a pixel of its window pixel.
        for iu in 0..=16 {
            for iv in 0..=8 {
                let (u, v) = (iu as f32 / 16.0, iv as f32 / 8.0);
                let (_, uv) = curved_sample(u, v, middle, flat.radius, alpha, width / ULTRAWIDE, tx, ty);
                assert!((uv[0] - u).abs() * wf as f32 <= 0.5, "{u} {v}: {uv:?}");
                assert!((uv[1] - v).abs() * hf as f32 <= 0.5, "{u} {v}: {uv:?}");
            }
        }
    }

    #[test]
    fn the_flat_texture_size_clamps_to_the_device_limit() {
        let (middle, _, _, tx, _) = warp(panel().true_fov(ULTRAWIDE));
        let panel = panel();
        let alpha = curved_alpha(panel.width(ULTRAWIDE), panel.radius);
        let edge = curved_edge_depth(panel.radius, alpha, panel.true_fov(ULTRAWIDE));
        let (wf, hf) = curved_flat_size((5120, 1440), middle, tx, panel.width(ULTRAWIDE) * 0.5, edge, 1024);
        assert!(wf <= 1024 && hf <= 1024, "{wf} x {hf}");
        assert!(wf >= 1 && hf >= 1, "{wf} x {hf}");
    }

    #[test]
    fn a_turned_screen_looks_along_its_yaw() {
        let screen = Screen { yaw: std::f32::consts::FRAC_PI_2, left: -1.0, right: 1.0, bottom: -1.0, top: 1.0 };
        let forward = screen.forward(Vec3::Z, Vec3::Y);
        assert!((forward - Vec3::X).length() < 1e-6, "{forward}");
    }
}

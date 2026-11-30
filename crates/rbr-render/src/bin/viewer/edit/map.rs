//! The stage editor's top-down map, pure: the plan view's geometry, its vector layers and its picking.
//!
//! The map looks straight down (north up) at the stage: [`MapView`] is the image (its centre in map metres, its width
//! in metres), [`ortho`] the view-projection the renderer draws the backdrop with. On top of the backdrop go the
//! vector layers ([`Layer`]), drawn by the serve `map` command and the window's map mode from the objects dump
//! (`edit::objects`), the driveline and the edits file.

use glam::Mat4;

use super::read_origin;
use crate::review::line::Line;

/// The stage's driveline in the map's frame (metres east and north, `s` the full stage's).
pub struct MapLine {
    pub origin: [f64; 2],
    pub line: Line,
}

impl MapLine {
    pub fn load(folder: &std::path::Path) -> Result<MapLine, String> {
        Ok(MapLine { origin: read_origin(folder)?, line: Line::load(folder)? })
    }

    /// The full-stage s range.
    pub fn range(&self) -> (f64, f64) {
        self.line.range()
    }

    /// The map position, height and compass heading at full-stage `s`.
    pub fn pose(&self, s: f64) -> [f64; 4] {
        let camera = self.line.pose(s);
        [
            self.origin[0] + f64::from(camera.position.x),
            self.origin[1] + f64::from(camera.position.z),
            f64::from(camera.position.y),
            f64::from(camera.yaw).to_degrees().rem_euclid(360.0),
        ]
    }

    /// The s of the line point nearest `(e, n)` and the lateral offset there (right of travel positive).
    pub fn project(&self, e: f64, n: f64) -> (f64, f64) {
        let p = glam::Vec3::new((e - self.origin[0]) as f32, 0.0, (n - self.origin[1]) as f32);
        let s = self.line.nearest(p);
        let camera = self.line.pose(s);
        let right = camera.right();
        let lateral = f64::from(p.x - camera.position.x) * f64::from(right.x)
            + f64::from(p.z - camera.position.z) * f64::from(right.z);
        (s, lateral)
    }

    /// The highest ground under the line, for the map camera's height.
    pub fn max_z(&self) -> f64 {
        let (lo, hi) = self.range();
        let mut z = self.line.at(lo)[2];
        let mut s = lo;
        while s <= hi {
            z = z.max(self.line.at(s)[2]);
            s += 50.0;
        }
        z.max(self.line.at(hi)[2])
    }
}

/// The plan view: the map (e, n) at the image's centre and the metres across its width (north up).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapView {
    pub centre: [f64; 2],
    pub span_m: f64,
    pub size: [u32; 2],
}

impl MapView {
    /// Metres per pixel.
    pub fn metres_per_pixel(&self) -> f64 {
        self.span_m / f64::from(self.size[0].max(1))
    }

    /// The pixel (x right, y down) of the map position (e, n).
    pub fn pixel(&self, e: f64, n: f64) -> [f64; 2] {
        let mpp = self.metres_per_pixel();
        [
            (e - self.centre[0]) / mpp + f64::from(self.size[0]) / 2.0,
            (self.centre[1] - n) / mpp + f64::from(self.size[1]) / 2.0,
        ]
    }

    /// The map position (e, n) under the pixel (x right, y down).
    pub fn map(&self, x: f64, y: f64) -> [f64; 2] {
        let mpp = self.metres_per_pixel();
        [
            self.centre[0] + (x - f64::from(self.size[0]) / 2.0) * mpp,
            self.centre[1] - (y - f64::from(self.size[1]) / 2.0) * mpp,
        ]
    }

    /// The map bounds in view: `[e0, n0, e1, n1]` (south-west to north-east).
    pub fn bounds(&self) -> [f64; 4] {
        let mpp = self.metres_per_pixel();
        let (hw, hh) = (self.span_m / 2.0, mpp * f64::from(self.size[1]) / 2.0);
        [self.centre[0] - hw, self.centre[1] - hh, self.centre[0] + hw, self.centre[1] + hh]
    }

    /// Zooms about the pixel `(x, y)` by `factor` (under 1: closer), keeping that pixel's map position.
    pub fn zoom_about(&mut self, x: f64, y: f64, factor: f64) {
        let before = self.map(x, y);
        self.span_m = (self.span_m * factor).clamp(10.0, 20_000.0);
        let after = self.map(x, y);
        self.centre = [self.centre[0] + before[0] - after[0], self.centre[1] + before[1] - after[1]];
    }

    /// Pans by the pixel delta `(dx, dy)` (the ground follows the pointer).
    pub fn pan_by(&mut self, dx: f64, dy: f64) {
        let mpp = self.metres_per_pixel();
        self.centre = [self.centre[0] - dx * mpp, self.centre[1] + dy * mpp];
    }
}

/// The vector layers over the map's backdrop. [`Layer::Edits`] (the edits file's items) is always on;
/// [`Layer::Osm`] is the OpenStreetMap overlay (roads, buildings, barriers, land use), off by default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layer {
    Driveline,
    Buildings,
    Trees,
    Hedges,
    Fences,
    Walls,
    Rails,
    Props,
    Poles,
    Verge,
    Osm,
    Edits,
}

impl Layer {
    /// The layers on by default (everything but the dense verge grass).
    pub fn defaults() -> Vec<Layer> {
        vec![
            Layer::Driveline,
            Layer::Buildings,
            Layer::Trees,
            Layer::Hedges,
            Layer::Fences,
            Layer::Walls,
            Layer::Rails,
            Layer::Props,
            Layer::Poles,
            Layer::Edits,
        ]
    }

    /// Every layer (for `layers: ["all"]`).
    pub fn all() -> Vec<Layer> {
        let mut layers = Layer::defaults();
        layers.push(Layer::Verge);
        layers.push(Layer::Osm);
        layers
    }

    /// Parses a layer name (`fences`, `walls`, `rails` apart, `barriers` for the three together).
    pub fn parse(name: &str) -> Option<Layer> {
        match name {
            "driveline" => Some(Layer::Driveline),
            "buildings" => Some(Layer::Buildings),
            "trees" => Some(Layer::Trees),
            "hedges" => Some(Layer::Hedges),
            "fences" | "barriers" => Some(Layer::Fences),
            "walls" => Some(Layer::Walls),
            "rails" | "guardrails" => Some(Layer::Rails),
            "props" => Some(Layer::Props),
            "poles" => Some(Layer::Poles),
            "verge" => Some(Layer::Verge),
            "osm" => Some(Layer::Osm),
            "edits" => Some(Layer::Edits),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Layer::Driveline => "driveline",
            Layer::Buildings => "buildings",
            Layer::Trees => "trees",
            Layer::Hedges => "hedges",
            Layer::Fences => "fences",
            Layer::Walls => "walls",
            Layer::Rails => "rails",
            Layer::Props => "props",
            Layer::Poles => "poles",
            Layer::Verge => "verge",
            Layer::Osm => "osm",
            Layer::Edits => "edits",
        }
    }
}

/// The nearest of `items` (map positions with their payload) to `(e, n)`, within `max_m` metres, with its distance.
pub fn nearest_within<T>(
    items: impl IntoIterator<Item = ([f64; 2], T)>,
    e: f64,
    n: f64,
    max_m: f64,
) -> Option<(T, f64)> {
    items
        .into_iter()
        .map(|(p, t)| (t, (p[0] - e).hypot(p[1] - n)))
        .filter(|(_, d)| *d <= max_m)
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// The straight-down view-projection over the map's centre (viewer-world `origin` is the stage's map origin): the eye
/// `height_m` over the centre looking down, north up, `span_m` across `aspect`'s width, with reversed depth (1 at the
/// near plane, 0 at the far one, as the renderer's perspective). The sky's matrix is the same: looking down there is
/// no sky to draw.
///
/// The matrix's last row is a perspective one's (the view direction and the eye): the renderer's reach and frustum
/// culling read the camera from there, so they keep working under the orthographic projection.
/// The straight-down view-projection over the map's centre (viewer-world `origin` is the stage's map origin): the eye
/// `height_m` over the centre looking down, north up, `span_m` across `aspect`'s width, with reversed depth (1 at the
/// near plane, 0 at the far one, as the renderer's perspective). The sky's matrix is the same: looking down there is
/// no sky to draw.
///
/// The renderer's reach culling and eye-derived systems read a perspective camera from this matrix, so the map shot
/// passes the frame an explicit eye as well ([`rbr_render::renderer::FrameView::eye`]); the matrix itself stays an
/// exact orthographic projection, so the map's pixels keep a uniform scale.
pub fn ortho(origin: [f64; 2], centre: [f64; 2], span_m: f64, aspect: f32, height_m: f32) -> (Mat4, Mat4) {
    let eye = glam::Vec3::new((centre[0] - origin[0]) as f32, height_m, (centre[1] - origin[1]) as f32);
    let view =
        glam::camera::lh::view::look_to_mat4(eye, glam::Vec3::new(0.0, -1.0, 0.0), glam::Vec3::new(0.0, 0.0, 1.0));
    let (hw, hh) = (span_m as f32 / 2.0, span_m as f32 / aspect / 2.0);
    let (near, far) = (1.0, 10_000.0);
    let projection = Mat4::from_cols(
        glam::Vec4::new(1.0 / hw, 0.0, 0.0, 0.0),
        glam::Vec4::new(0.0, 1.0 / hh, 0.0, 0.0),
        glam::Vec4::new(0.0, 0.0, -1.0 / (far - near), 0.0),
        glam::Vec4::new(0.0, 0.0, far / (far - near), 1.0),
    );
    let vp = projection * view;
    (vp, vp)
}

/// What one map shot drew: the RGBA pixels and the layers' counts, the sidecar's objects, the backdrop's
/// counts and the milliseconds it took. Shared by the serve `map` command and the window's map mode.
pub struct Rendered {
    pub rgba: Vec<u8>,
    pub drawn: std::collections::HashMap<String, usize>,
    pub sidecar: Vec<serde_json::Value>,
    pub stats: rbr_render::renderer::FrameStats,
    pub ms: f64,
    /// The backdrop drawn and its note (tiles used, blank share, missing OSM squares), for the corner label.
    pub backdrop: super::backdrop::Backdrop,
    pub note: String,
}

/// Renders `view` of the stage: the `backdrop` under the vector `layers` (`size` pixels). The window passes its
/// renderer and format; the serve command its target's. `Stage` is the orthographic render of what the build draws;
/// `Ortho` and `Lidar` stitch the project folder's cached tiles (`map_data`, never fetched); `None` is plain.
/// The OSM layer reads `map_data`'s cached Overpass answers. Gaps and missing squares go to the corner note, never
/// the network.
#[allow(clippy::too_many_arguments)]
pub fn render_map(
    renderer: &mut rbr_render::renderer::Renderer,
    format: wgpu::TextureFormat,
    line: &MapLine,
    objects: &super::objects::Objects,
    edits: &rbr_stage_edits::Edits,
    view: &MapView,
    layers: &[Layer],
    settle: u32,
    backdrop: super::backdrop::Backdrop,
    map_data: Option<&super::backdrop::MapData>,
) -> Result<Rendered, String> {
    use super::backdrop::Backdrop;
    let size = (view.size[0], view.size[1]);
    let started = std::time::Instant::now();
    let mut paint_note = String::new();
    let mut drawn_tiles: Option<usize> = Option::None;
    let (rgb, stats) = match backdrop {
        Backdrop::Stage => {
            let aspect = size.0 as f32 / size.1 as f32;
            let height = (line.max_z() + 400.0) as f32;
            let (vp, _) = ortho(line.origin, view.centre, view.span_m, aspect, height);
            renderer.restart_frames();
            let eye = glam::Vec3::new(
                (view.centre[0] - line.origin[0]) as f32,
                height,
                (view.centre[1] - line.origin[1]) as f32,
            );
            for _ in 0..settle {
                renderer.render_offscreen_ortho(size, vp, eye).map_err(|e| format!("{e:?}"))?;
            }
            let (stats, pixels) = renderer.render_offscreen_ortho(size, vp, eye).map_err(|e| format!("{e:?}"))?;
            renderer.reset_history();
            (super::super::serve::to_rgb(&pixels, format), stats)
        }
        Backdrop::None => (super::tiles::BLANK.repeat(size.0 as usize * size.1 as usize), Default::default()),
        Backdrop::Ortho | Backdrop::Lidar => {
            let what = if backdrop == Backdrop::Ortho { "ortho" } else { "lidar-map" };
            match map_data {
                Some(data) => match super::tiles::paint(view, &data.root(what)) {
                    Ok(painted) => {
                        if painted.blank_share > super::tiles::BLANK_SHARE {
                            paint_note = format!("{} PCT BLANK", (painted.blank_share * 100.0).round() as u32);
                        }
                        drawn_tiles = Some(painted.tiles);
                        (painted.rgb, Default::default())
                    }
                    Err(e) => {
                        paint_note = e.to_uppercase();
                        (super::tiles::BLANK.repeat(size.0 as usize * size.1 as usize), Default::default())
                    }
                },
                Option::None => {
                    paint_note = "NO MAP DATA".to_owned();
                    (super::tiles::BLANK.repeat(size.0 as usize * size.1 as usize), Default::default())
                }
            }
        }
    };
    let mut canvas = super::map_draw::Canvas::new(size.0, size.1, rgb);
    let mut drawn = std::collections::HashMap::new();
    let mut sidecar = Vec::new();
    if layers.contains(&Layer::Osm) {
        let data = map_data.expect("the osm layer needs map data (checked by the caller)");
        let overlay = super::osm::load(&data.root("osm"), view);
        super::osm::draw(&mut canvas, view, &overlay, &mut drawn);
        if !overlay.missing.is_empty() {
            drawn.insert("osm_missing".to_owned(), overlay.missing.len());
        }
    }
    if let Some(tiles) = drawn_tiles {
        let what = if backdrop == Backdrop::Ortho { "ortho" } else { "lidar_map" };
        drawn.insert(format!("{what}_tiles"), tiles);
    }
    super::map_draw::draw_layers(&mut canvas, view, line, objects, edits, layers, &mut drawn, &mut sidecar);
    let mut note = paint_note;
    if let Some(n) = drawn.get("osm_missing") {
        if !note.is_empty() {
            note += " / ";
        }
        note += &format!("OSM {n} SQUARES MISSING");
    }
    super::map_draw::backdrop_label(&mut canvas, view, backdrop, layers.contains(&Layer::Osm), &note);
    Ok(Rendered {
        rgba: canvas.rgb,
        drawn,
        sidecar,
        stats,
        ms: started.elapsed().as_secs_f64() * 1000.0,
        backdrop,
        note,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> MapView {
        MapView { centre: [1000.0, 2000.0], span_m: 200.0, size: [800, 600] }
    }

    #[test]
    fn pixels_round_trip_and_north_is_up() {
        let v = view();
        // 0.25 m a pixel; the centre pixel is the centre.
        assert!((v.metres_per_pixel() - 0.25).abs() < 1e-12);
        assert_eq!(v.pixel(1000.0, 2000.0), [400.0, 300.0]);
        // East is right, north is up (smaller y).
        assert_eq!(v.pixel(1100.0, 2000.0), [800.0, 300.0]);
        assert_eq!(v.pixel(1000.0, 2100.0), [400.0, -100.0]);
        for (e, n) in [(900.0, 1900.0), (1075.5, 2033.25)] {
            let [x, y] = v.pixel(e, n);
            let [e2, n2] = v.map(x, y);
            assert!((e - e2).abs() + (n - n2).abs() < 1e-9, "{e} {n}");
        }
    }

    #[test]
    fn zooming_keeps_the_cursor_s_ground_and_panning_follows_the_pointer() {
        let mut v = view();
        v.zoom_about(600.0, 100.0, 0.5);
        assert!((v.span_m - 100.0).abs() < 1e-9);
        // The cursor's ground (1050, 2050) is still under the cursor.
        let [e, n] = v.map(600.0, 100.0);
        assert!((e - 1050.0).abs() + (n - 2050.0).abs() < 1e-9, "{e} {n}");
        v.pan_by(40.0, -20.0);
        // The ground follows the pointer: 40 px right and 20 px up (at 0.125 m/px) move the centre left and down.
        assert!((v.centre[0] - 1020.0).abs() < 1e-9 && (v.centre[1] - 2022.5).abs() < 1e-9, "{:?}", v.centre);
    }

    #[test]
    fn layers_parse_and_default_to_everything_but_verge_and_osm() {
        assert_eq!(Layer::parse("guardrails"), Some(Layer::Rails));
        assert_eq!(Layer::parse("barriers"), Some(Layer::Fences));
        assert_eq!(Layer::parse("osm"), Some(Layer::Osm));
        assert!(Layer::parse("bogus").is_none());
        assert!(!Layer::defaults().contains(&Layer::Verge));
        assert!(!Layer::defaults().contains(&Layer::Osm));
        assert!(Layer::defaults().contains(&Layer::Edits));
        assert!(Layer::all().contains(&Layer::Verge));
        assert!(Layer::all().contains(&Layer::Osm));
    }

    #[test]
    fn the_nearest_item_within_reach_wins() {
        let items = [([0.0, 0.0], "a"), ([5.0, 0.0], "b"), ([2.0, 0.0], "c")];
        assert_eq!(nearest_within(items.into_iter(), 3.0, 0.0, 2.0), Some(("c", 1.0)));
        assert_eq!(nearest_within(items.into_iter(), 3.0, 0.0, 0.5), None);
    }

    #[test]
    fn the_ortho_view_looks_straight_down_with_north_up() {
        let (vp, sky) = ortho([0.0, 0.0], [100.0, 200.0], 200.0, 16.0 / 9.0, 1000.0);
        assert_eq!(vp, sky);
        // The centre (viewer (100, y, 200)) projects to the middle of clip space.
        let clip = vp * glam::Vec4::new(100.0, 300.0, 200.0, 1.0);
        let ndc = clip.truncate() / clip.w;
        assert!(ndc.x.abs() + ndc.y.abs() < 1e-5, "{ndc}");
        // A point 50 m east and 25 m north of the centre is right and up (the image is 200 x 112.5 m).
        let clip = vp * glam::Vec4::new(150.0, 300.0, 225.0, 1.0);
        let ndc = clip.truncate() / clip.w;
        assert!((ndc.x - 0.5).abs() < 1e-5 && (ndc.y - 25.0 / 56.25).abs() < 1e-5, "{ndc}");
        // The ground (y = 0) is between near (1) and far (0) in depth.
        assert!((0.0..=1.0).contains(&ndc.z), "{ndc}");
    }
}

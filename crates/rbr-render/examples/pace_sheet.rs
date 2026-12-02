//! Contact sheet of the disc-less pace-note icons: every [`Kind`] left and right, at full and faint alpha,
//! on dark and bright-sky backgrounds, as our vector path draws them (no menu bank). Drawn with the same headless
//! egui [`paint`] the HUD uses, tessellated and rasterized here on the CPU.
//!
//! Run: `cargo run -p rbr-render --example pace_sheet` (writes `/tmp/discless-pace-icons/sheet.png`).
//! `--sprites` uses the install's sprites (`RBR_DATA`), `--scale N` renders N pixels per point (1 is HUD size),
//! and `--out FILE` chooses the PNG.

use std::collections::HashMap;

use egui::{Align2, ClippedPrimitive, Color32, ColorImage, FontId, Pos2, Rect, TextureId, Vec2};
use rbr_formats::data::Data;
use rbr_render::hud::pace::{self, Kind, Mods, Symbol};
use rbr_render::hud::stock::pace::{paint, Sprites, SIZE};

/// Points per cell and the render scale.
const CELL: Vec2 = Vec2::new(120.0, 112.0);

fn main() {
    let mut scale = 2.0;
    let mut sprites = Sprites::default();
    let mut out = "/tmp/discless-pace-icons/sheet.png".to_owned();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--sprites" => {
                let data = Data::from_env().expect("--sprites needs RBR_DATA");
                sprites = Sprites::load(&data);
            }
            "--scale" => scale = args.next().expect("--scale needs a number").parse().expect("scale"),
            "--out" => out = args.next().expect("--out needs a file"),
            _ => panic!("unknown argument {arg}: use --sprites, --scale N or --out FILE"),
        }
    }
    let rows = sheet_rows();
    let cols = rows.iter().map(|r| r.cells.len()).max().unwrap_or(1);
    let size = Vec2::new(cols as f32 * CELL.x, rows.len() as f32 * CELL.y);
    let ctx = egui::Context::default();
    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), ..Default::default() };
    let full = ctx.run_pass(raw, |ctx| {
        sprites.upload(ctx);
        let painter = ctx.layer_painter(egui::LayerId::background());
        for (row, r) in rows.iter().enumerate() {
            for (col, cell) in r.cells.iter().enumerate() {
                let origin = Vec2::new(col as f32 * CELL.x, row as f32 * CELL.y);
                let bg = if col % 2 == 0 { Color32::from_rgb(16, 20, 28) } else { Color32::from_rgb(154, 193, 230) };
                painter.rect_filled(Rect::from_min_size(origin.to_pos2(), CELL), 0.0, bg);
                let rect =
                    Rect::from_center_size((origin + Vec2::new(CELL.x / 2.0, CELL.y / 2.0 - 12.0)).to_pos2(), SIZE);
                paint(&painter, rect, &cell.symbol, cell.alpha, &sprites);
                let ink = if col % 2 == 0 { Color32::from_gray(200) } else { Color32::from_gray(30) };
                painter.text(
                    (origin + Vec2::new(CELL.x / 2.0, CELL.y - 16.0)).to_pos2(),
                    Align2::CENTER_CENTER,
                    &cell.caption,
                    FontId::proportional(15.0),
                    ink,
                );
            }
        }
    });
    let mut textures: HashMap<TextureId, ColorImage> = HashMap::new();
    let mut full = full;
    for (id, deltas) in &full.textures_delta.set {
        for delta in deltas {
            let egui::ImageData::Color(image) = &delta.image;
            match delta.pos {
                None => {
                    textures.insert(*id, (**image).clone());
                }
                Some([x, y]) => {
                    let dst = textures.get_mut(id).expect("atlas patch without a base");
                    for (row, pixels) in image.pixels.chunks(image.width()).enumerate() {
                        let start = (y + row) * dst.width() + x;
                        dst.pixels[start..start + pixels.len()].copy_from_slice(pixels);
                    }
                }
            }
        }
    }
    // The deltas are rasterized above; mark them handled so the drop guard stays quiet.
    full.textures_delta.clear();
    let primitives = ctx.tessellate(full.shapes, scale);
    let mut sheet = Sheet::new((size.x * scale) as u32, (size.y * scale) as u32);
    for ClippedPrimitive { clip_rect, primitive } in &primitives {
        let egui::epaint::Primitive::Mesh(mesh) = primitive else { continue };
        let texture = textures.get(&mesh.texture_id).expect("tessellated texture");
        sheet.draw_mesh(clip_rect, mesh, texture, scale);
    }
    std::fs::create_dir_all(std::path::Path::new(&out).parent().unwrap()).unwrap();
    sheet.save(&out);
    eprintln!("wrote {out} ({} rows, scale {scale})", rows.len());
}

struct Cell {
    caption: String,
    symbol: Symbol,
    alpha: f32,
}

struct Row {
    cells: Vec<Cell>,
}

fn cell(caption: &str, symbol: Symbol, alpha: f32) -> Cell {
    Cell { caption: caption.to_owned(), symbol, alpha }
}

/// One row per kind: left and right at full alpha on dark, then faint on a bright sky.
fn sheet_rows() -> Vec<Row> {
    let mut rows = Vec::new();
    for grade in 1..=6u8 {
        // Corner tags: 0-5 the left corners hairpin-to-easy, 6-11 the right ones easy-to-hairpin.
        let left = pace::symbol(grade as u32 - 1).unwrap();
        let right = pace::symbol(12 - grade as u32).unwrap();
        assert_eq!((left.kind, right.kind), (Kind::Corner(7 - grade), Kind::Corner(7 - grade)));
        let name = pace::label(&left);
        // The number the co-driver calls (the built-in pack's 1-6 ladder, 6 fastest; `H` the hairpin).
        let called = if grade == 1 { "H".to_owned() } else { grade.to_string() };
        rows.push(Row {
            cells: vec![
                cell(&format!("{name} {called} L"), left, 1.0),
                cell(&format!("{name} {called} R"), right, 1.0),
                cell(&format!("{name} {called} L faint"), left, 0.3),
                cell(&format!("{name} {called} R faint"), right, 0.3),
            ],
        });
    }
    let singles = [
        (12u32, "twisty"),
        (14, "narrows"),
        (16, "over crest"),
        (17, "ford"),
        (18, "caution"),
        (25, "flat"),
        (27, "bridge"),
        (28, "straight"),
    ];
    for (tag, name) in singles {
        let base = pace::symbol(tag).unwrap();
        let (left, right) = (Symbol { left: true, ..base }, Symbol { left: false, ..base });
        rows.push(Row {
            cells: vec![
                cell(&format!("{name} L"), left, 1.0),
                cell(&format!("{name} R"), right, 1.0),
                cell(&format!("{name} L faint"), left, 0.3),
                cell(&format!("{name} R faint"), right, 0.3),
            ],
        });
    }
    // The corner's marks (the plugin's modifier calls and the 1.02 bits): a right and a left corner, each alone and
    // together.
    let marked = [
        [("cut", Mods::CUT), ("don't cut", Mods::DONT_CUT), ("long", Mods::LONG), ("tightens", Mods::TIGHTENS)],
        [
            ("tightens bad", Mods::TIGHTENS_BAD),
            ("maybe", Mods::MAYBE),
            ("long+tightens", Mods::LONG | Mods::TIGHTENS),
            ("cut+long+maybe", Mods::CUT | Mods::LONG | Mods::MAYBE),
        ],
    ];
    for (tag, side) in [(8u32, "R"), (3, "L")] {
        for row in marked {
            let base = pace::symbol(tag).unwrap();
            let cells = row.map(|(name, mods)| cell(&format!("{name} {side}"), Symbol { mods, ..base }, 1.0));
            rows.push(Row { cells: cells.into() });
        }
    }
    rows.push(Row {
        cells: vec![
            cell(
                "CUT words",
                Symbol { kind: Kind::Text("CUT"), left: false, mods: Mods::default(), colour: [1.0, 1.0, 1.0], tag: 0 },
                1.0,
            ),
            cell(
                "long call words",
                Symbol {
                    kind: Kind::Text("A VERY LONG CUSTOM CALL NAME"),
                    left: true,
                    mods: Mods::default(),
                    colour: [1.0, 1.0, 1.0],
                    tag: 0,
                },
                1.0,
            ),
        ],
    });
    rows
}

/// A premultiplied-alpha RGBA buffer the tessellated meshes blend into.
struct Sheet {
    width: u32,
    height: u32,
    pixels: Vec<[f32; 4]>,
}

impl Sheet {
    fn new(width: u32, height: u32) -> Sheet {
        Sheet { width, height, pixels: vec![[0.0; 4]; (width * height) as usize] }
    }

    fn draw_mesh(&mut self, clip: &Rect, mesh: &egui::epaint::Mesh, texture: &ColorImage, scale: f32) {
        let (tw, th) = (texture.width() as f32, texture.height() as f32);
        let (x0, y0) = ((clip.min.x * scale) as i32, (clip.min.y * scale) as i32);
        let (x1, y1) = ((clip.max.x * scale).ceil() as i32, (clip.max.y * scale).ceil() as i32);
        for tri in mesh.indices.chunks(3) {
            let [a, b, c] = [tri[0] as usize, tri[1] as usize, tri[2] as usize].map(|i| &mesh.vertices[i]);
            let pa = [a.pos.x * scale, a.pos.y * scale];
            let pb = [b.pos.x * scale, b.pos.y * scale];
            let pc = [c.pos.x * scale, c.pos.y * scale];
            let area = (pb[0] - pa[0]) * (pc[1] - pa[1]) - (pb[1] - pa[1]) * (pc[0] - pa[0]);
            if area == 0.0 {
                continue;
            }
            let (lox, hix) = (pa[0].min(pb[0]).min(pc[0]).floor() as i32, pa[0].max(pb[0]).max(pc[0]).ceil() as i32);
            let (loy, hiy) = (pa[1].min(pb[1]).min(pc[1]).floor() as i32, pa[1].max(pb[1]).max(pc[1]).ceil() as i32);
            for y in loy.max(y0)..hiy.min(y1).min(self.height as i32) {
                for x in lox.max(x0)..hix.min(x1).min(self.width as i32) {
                    let p = [x as f32 + 0.5, y as f32 + 0.5];
                    let w0 = ((pb[0] - p[0]) * (pc[1] - p[1]) - (pb[1] - p[1]) * (pc[0] - p[0])) / area;
                    let w1 = ((pc[0] - p[0]) * (pa[1] - p[1]) - (pc[1] - p[1]) * (pa[0] - p[0])) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    let uv = [
                        (w0 * a.uv.x + w1 * b.uv.x + w2 * c.uv.x) * (tw - 1.0),
                        (w0 * a.uv.y + w1 * b.uv.y + w2 * c.uv.y) * (th - 1.0),
                    ];
                    let texel = sample(texture, uv[0], uv[1]);
                    let blend = |v: &Color32| {
                        let v = v.to_array();
                        [v[0] as f32 / 255.0, v[1] as f32 / 255.0, v[2] as f32 / 255.0, v[3] as f32 / 255.0]
                    };
                    let (ca, cb, cc) = (blend(&a.color), blend(&b.color), blend(&c.color));
                    let vcol = [
                        w0 * ca[0] + w1 * cb[0] + w2 * cc[0],
                        w0 * ca[1] + w1 * cb[1] + w2 * cc[1],
                        w0 * ca[2] + w1 * cb[2] + w2 * cc[2],
                        w0 * ca[3] + w1 * cb[3] + w2 * cc[3],
                    ];
                    // Premultiplied source-over: the vertex colour and the texel multiply first.
                    let src = [vcol[0] * texel[0], vcol[1] * texel[1], vcol[2] * texel[2], vcol[3] * texel[3]];
                    let dst = &mut self.pixels[(y * self.width as i32 + x) as usize];
                    let keep = 1.0 - src[3];
                    *dst = [
                        src[0] + dst[0] * keep,
                        src[1] + dst[1] * keep,
                        src[2] + dst[2] * keep,
                        src[3] + dst[3] * keep,
                    ];
                }
            }
        }
    }

    fn save(&self, path: &str) {
        let mut raw = Vec::with_capacity((self.width * self.height * 4) as usize);
        for pixel in &self.pixels {
            let (r, g, b, a) = (pixel[0], pixel[1], pixel[2], pixel[3]);
            // The sheet starts transparent; unpremultiply for the PNG.
            let rgb = if a > 0.0 { [r / a, g / a, b / a] } else { [0.0, 0.0, 0.0] };
            raw.extend([rgb[0], rgb[1], rgb[2], a].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8));
        }
        image::RgbaImage::from_raw(self.width, self.height, raw).expect("sheet size").save(path).expect("sheet PNG");
    }
}

/// Bilinear sample of the atlas as premultiplied 0..1 RGBA.
fn sample(texture: &ColorImage, x: f32, y: f32) -> [f32; 4] {
    let (w, h) = (texture.width() as f32, texture.height() as f32);
    let (x, y) = (x.clamp(0.0, w - 1.0), y.clamp(0.0, h - 1.0));
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(w as usize - 1), (y0 + 1).min(h as usize - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let at = |x: usize, y: usize| {
        let c = texture.pixels[y * texture.width() + x].to_array();
        [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, c[3] as f32 / 255.0]
    };
    let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
    std::array::from_fn(|i| {
        a[i] * (1.0 - fx) * (1.0 - fy) + b[i] * fx * (1.0 - fy) + c[i] * (1.0 - fx) * fy + d[i] * fx * fy
    })
}

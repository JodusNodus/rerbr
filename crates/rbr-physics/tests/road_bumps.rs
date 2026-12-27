//! The bumps our car's wheels may ride (`rbr_world::handle::road_bump`) are NGP's: the sines its wheel adds to the
//! ground (`rbr_physics::wheel::tag_blend`), on every material pair at places over a stage.

use rbr_formats::world::material;
use rbr_physics::wheel::tag_blend::{blend, Material};
use rbr_world::handle::road_bump;

#[test]
fn the_bumps_are_ngp_s() {
    let ngp = |tag: u32| {
        let (gain, period) = material(tag).bumps();
        Material { period, gain, blend_value: 0.0, total_value: 0.0 }
    };
    let (mut highest, mut bumpy) = (0.0f32, 0);
    for tag in 0..256u32 {
        bumpy += u32::from(material(tag).bumps().1 != 0.0);
        for k in 0..40u32 {
            let tags = [tag, (tag + 7 * k) % 256];
            let share = k as f32 / 39.0;
            let (x, y) = (-1700.0 + 83.37 * k as f32, 2100.0 - 57.91 * k as f32);
            let ours = road_bump(tags, share, [x, y, 12.0]);
            let (theirs, _) = blend(tags.map(ngp), share, x, y);
            // NGP takes the angle in f32, some 40,000 rad this far out: 4 mrad of a bump of millimetres.
            assert!((ours - theirs).abs() < 1e-4, "{tags:?} at {x}, {y}: {ours} against {theirs}");
            highest = highest.max(ours.abs());
        }
    }
    assert!(bumpy > 20 && (0.004..0.03).contains(&highest), "{bumpy} materials, {highest} m at most");
}

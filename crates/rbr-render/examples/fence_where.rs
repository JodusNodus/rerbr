//! Lists a stage's fence groups (type, texture, position) to aim review cameras: `fence_where STAGE`.

use std::path::PathBuf;

fn main() {
    let install = PathBuf::from(std::env::var("RBR_DATA").expect("RBR_DATA"));
    let stage = std::env::args().nth(1).expect("stage");
    let path = rbr_formats::stage_files::file_in(&install.join("Maps"), &stage, "fnc");
    let file = rbr_formats::fnc::parse(&std::fs::read(path).expect("fnc")).expect("parse");
    let name = |i: u32| {
        file.textures
            .get(i as usize)
            .map(|n| String::from_utf8_lossy(n.split(|&b| b == 0).next().unwrap()).into_owned())
    };
    for (i, g) in file.groups.iter().enumerate() {
        println!(
            "{i:3} type {} material {:?} rail {:?} posts {:3} post {:.1?}",
            g.fence_type,
            name(g.material),
            name(g.rail_material),
            g.posts.len(),
            g.posts[g.posts.len() / 2].position
        );
    }
}

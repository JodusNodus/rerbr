//! The generated world tables (`world`, `world_tables`) against NGP's `Physics/physics.lsp`: the embedded tree is the
//! file's but for the material manager's values (NGP.dll's stage table is applied in them) and the time step. Runs
//! only when `RBR_NGP_PHYSICS` names the `physics.rbz` (and, for the values, `RBR_NGP_DLL` NGP 7.4.778's DLL).

use rbr_formats::lsp::{self, Node};
use rbr_formats::lsp_keys::Class;
use rbr_formats::lsp_keys_ngp::ngp_key_offset;
use rbr_formats::{ngp, rbz, world};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;
use std::path::PathBuf;

fn root_of(file: &[Node]) -> Vec<Node> {
    match file {
        [Node::List(outer)] => match outer.as_slice() {
            [Node::List(items)] => items.clone(),
            _ => panic!("no root group"),
        },
        _ => panic!("no root group"),
    }
}

/// The material manager's group of the root items: its entries by name, each entry's keys with their value atoms.
fn manager(items: &[Node]) -> BTreeMap<String, Vec<Node>> {
    let at = items.iter().position(|n| *n == Node::Atom("MaterialManager".into())).expect("a material manager");
    let Node::List(group) = &items[at + 1] else { panic!("no manager group") };
    group[1..]
        .chunks(2)
        .map(|pair| match pair {
            [Node::Atom(name), Node::List(body)] => (name.clone(), body[1..].to_vec()),
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn the_embedded_tree_is_physics_lsp_with_the_tables_values() {
    let Some(path) = std::env::var_os("RBR_NGP_PHYSICS").map(PathBuf::from) else {
        eprintln!("skipping: RBR_NGP_PHYSICS not set");
        return;
    };
    let mut zip = rbz::open(&path).unwrap();
    let mut text = String::new();
    rbz::by_name(&mut zip, "Physics/physics.lsp").unwrap().read_to_string(&mut text).unwrap();
    let file = root_of(&lsp::parse(&text).unwrap());
    let ours = root_of(&world::nodes());
    assert_eq!(file.len(), ours.len(), "the root group's items");

    // Everything but the manager's group and two values is the file's: the keys, the definitions, the flags.
    let mut differing = BTreeSet::new();
    for (k, (a, b)) in file.iter().zip(&ours).enumerate() {
        if a != b {
            differing.insert(k);
        }
    }
    let name = |k: usize| match &file[k - 1] {
        Node::Atom(key) => key.clone(),
        other => format!("{other:?}"),
    };
    let differing: Vec<String> = differing.into_iter().map(name).collect();
    assert_eq!(differing, ["MaxTimeStep", "MaterialManager"], "the items that differ from the file");
    assert_eq!(
        file[file.iter().position(|n| *n == Node::Atom("vecGravity".into())).unwrap() + 3],
        ours[ours.iter().position(|n| *n == Node::Atom("vecGravity".into())).unwrap() + 3]
    );

    // The manager: the same entries with the same keys; the values are the file's where the DLL's stage table
    // leaves them (checked with the DLL).
    let (want, got) = (manager(&file), manager(&ours));
    assert_eq!(want.keys().collect::<Vec<_>>(), got.keys().collect::<Vec<_>>(), "the material entries");
    let words = std::env::var_os("RBR_NGP_DLL")
        .and_then(|dll| ngp::parse(&std::fs::read(dll).ok()?).ok())
        .map(|t| t.stage[0].iter().map(|&(offset, _)| offset).collect::<BTreeSet<u32>>());
    let mut same = 0;
    for (name, body) in &want {
        let keys = |b: &[Node]| -> Vec<String> {
            b.iter()
                .filter_map(|n| {
                    matches!(n, Node::Atom(a) if a.parse::<f64>().is_err() && !a.starts_with(['+', '-'])).then(|| {
                        match n {
                            Node::Atom(a) => a.clone(),
                            _ => unreachable!(),
                        }
                    })
                })
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect()
        };
        assert_eq!(keys(body), keys(&got[name]), "{name}: keys");
        let id = ngp_key_offset(Class::MaterialManager, name);
        let written = id.zip(words.as_ref()).is_some_and(|(id, w)| w.contains(&(0x18 + 0xc + id * 0x160 + 0x48)));
        if words.is_some() && !written {
            let sorted = |b: &[Node]| -> BTreeMap<String, Vec<f32>> {
                let mut out = BTreeMap::<String, Vec<f32>>::new();
                let mut key = String::new();
                for n in b {
                    if let Node::Atom(a) = n {
                        match a.parse::<f64>() {
                            Ok(v) => out.get_mut(&key).unwrap().push(v as f32),
                            Err(_) if a.starts_with(['+', '-']) => {}
                            Err(_) => {
                                key = a.clone();
                                out.insert(key.clone(), vec![]);
                            }
                        }
                    }
                }
                out
            };
            assert_eq!(sorted(body), sorted(&got[name]), "{name}: values the stage table leaves");
            same += 1;
        }
    }
    eprintln!("{} material entries, {same} with the file's own values", want.len());
}

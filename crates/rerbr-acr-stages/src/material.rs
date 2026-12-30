//! A material: the game's material instances with their parents' values, down to the material whose shader draws them.
use crate::content::Content;
use crate::level::after_props;
use crate::package::{Object, Package};
use crate::props::{self, Props, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

/// How a material is mixed with what is behind it (`EBlendMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Blend {
    #[default]
    Opaque,
    /// Cut out where its opacity is under [`Material::clip`].
    Masked,
    /// Mixed by its opacity, or added or multiplied.
    Translucent,
}

/// What a material instance and its parents set, by parameter name.
#[derive(Clone, Debug, Default)]
pub struct Material {
    /// The material whose shader draws it, its package's path; empty where it is not installed.
    pub root: Arc<str>,
    pub textures: BTreeMap<Arc<str>, Arc<str>>,
    pub numbers: BTreeMap<Arc<str>, f64>,
    pub colours: BTreeMap<Arc<str>, [f64; 4]>,
    pub switches: BTreeMap<Arc<str>, bool>,
    pub blend: Blend,
    pub two_sided: bool,
    pub clip: f64,
    /// Lit as water: Unreal's shading model for it.
    pub water: bool,
}

impl Material {
    /// The texture `name` holds, `None` where that is one of the masters' stand-ins for a texture nobody gave.
    pub fn texture(&self, name: &str) -> Option<&Arc<str>> {
        self.textures.get(name).filter(|t| {
            let path = t.to_lowercase();
            !["placeholder", "default", "/engine/"].iter().any(|own| path.contains(own))
        })
    }

    pub fn number(&self, name: &str, or: f64) -> f64 {
        self.numbers.get(name).copied().unwrap_or(or)
    }

    pub fn switch(&self, name: &str, or: bool) -> bool {
        self.switches.get(name).copied().unwrap_or(or)
    }
}

/// `MSM_SingleLayerWater`.
const WATER: f64 = 10.;

/// The parents of an instance are followed no farther than this: a longer chain is a ring.
const DEEPEST: usize = 32;

fn blend(v: f64) -> Blend {
    match v as u32 {
        0 => Blend::Opaque,
        1 => Blend::Masked,
        _ => Blend::Translucent,
    }
}

/// The values of `list` by the names of their parameters, kept where the child did not set them.
fn keep<T>(into: &mut BTreeMap<Arc<str>, T>, list: &[Value], value: impl Fn(&Props) -> Option<T>) {
    for p in list.iter().filter_map(Value::structure) {
        let Some(Value::Name(name)) = p.structure("ParameterInfo").and_then(|i| i.get("Name")) else { continue };
        if let Some(value) = value(p) {
            into.entry(name.clone()).or_insert(value);
        }
    }
}

/// The material `object`: one inside `package`, that of the component that names it, or another package's.
pub fn read(content: &Content, package: Option<&Package>, object: &Object) -> Result<Material, String> {
    let mut out = Material { clip: 0.3333, ..Material::default() };
    let (mut blended, mut sided, mut clipped) = (false, false, false);
    let mut opened: Option<Package> = None;
    let mut next = Some(object.clone());
    for _ in 0..DEEPEST {
        let Some(object) = next.take() else { return Ok(out) };
        if let Object::Package(path) = &object {
            if !content.has(path) {
                return Ok(out);
            }
            opened = Some(Package::open(content, path)?);
        }
        let Some(package) = opened.as_ref().or(package) else { return Ok(out) };
        let at = match object {
            Object::Export(at) => at,
            Object::Script(_) => return Ok(out),
            Object::Package(_) => {
                let known = |class| package.first(class);
                match known("MaterialInstanceConstant").or_else(|| known("Material")) {
                    Some(at) => at,
                    None => return Err(format!("{}: no material in it", package.path)),
                }
            }
        };
        let class = package.exports().get(at).map_or("", |e| e.class_name());
        let data = package.data(at)?;
        if class == "Material" {
            let (p, end) = package.props(at, &data)?;
            if !blended {
                out.blend = blend(p.number("BlendMode", 0.));
            }
            if !sided {
                out.two_sided = p.bool("TwoSided", false);
            }
            out.water = p.number("ShadingModel", 0.) == WATER;
            if !clipped {
                out.clip = p.number("OpacityMaskClipValue", out.clip);
            }
            out.root = package.path.as_str().into();
            defaults(&mut out, package, &data, end)?;
            return Ok(out);
        }
        // A dynamic instance has the same values as a constant one.
        let (p, _) = package.props_as(at, "MaterialInstanceConstant", &data)?;
        keep(&mut out.textures, p.items("TextureParameterValues"), |p| {
            p.object("ParameterValue").and_then(Object::package).cloned()
        });
        keep(&mut out.numbers, p.items("ScalarParameterValues"), |p| Some(p.number("ParameterValue", 0.)));
        keep(&mut out.colours, p.items("VectorParameterValues"), |p| Some(p.get("ParameterValue")?.vector()));
        if let Some(set) = p.structure("StaticParametersRuntime") {
            keep(&mut out.switches, set.items("StaticSwitchParameters"), |p| {
                p.bool("bOverride", false).then(|| p.bool("Value", false))
            });
        }
        if let Some(over) = p.structure("BasePropertyOverrides") {
            // Cooked instances hold what they override without the marks that they do.
            if let Some(v) = over.get("BlendMode").filter(|_| !blended) {
                (out.blend, blended) = (blend(v.number()), true);
            }
            if let Some(v) = over.get("TwoSided").filter(|_| !sided) {
                (out.two_sided, sided) = (v.number() != 0., true);
            }
            if let Some(v) = over.get("OpacityMaskClipValue").filter(|_| !clipped) {
                (out.clip, clipped) = (v.number(), true);
            }
        }
        next = p.object("Parent").cloned();
    }
    Err(format!("{object:?}: its parents form a ring"))
}

/// The values the material's own parameters have where no instance sets them.
fn defaults(out: &mut Material, package: &Package, data: &[u8], end: usize) -> Result<(), String> {
    let mut r = after_props(data, end)?;
    if r.u32()? == 0 {
        return Ok(());
    }
    let p = props::read_before(&mut r, "MaterialCachedExpressionData", "MaterialLayers", &package.tables)
        .map_err(|e| format!("{}: its parameters: {e}", package.path))?;
    let names = |kind: &str| -> Vec<Arc<str>> {
        let entries = p.structure(kind).map_or(&[][..], |e| e.items("ParameterInfoSet"));
        entries.iter().filter_map(|e| Some(e.structure()?.text("Name").into())).collect()
    };
    let (numbers, colours, textures) = (names("RuntimeEntries"), names("RuntimeEntries.1"), names("RuntimeEntries.3"));
    for (name, value) in numbers.into_iter().zip(props::floats(p.numbers("ScalarValues"))) {
        out.numbers.entry(name).or_insert(value.into());
    }
    for (name, value) in colours.into_iter().zip(p.items("VectorValues")) {
        out.colours.entry(name).or_insert(value.vector());
    }
    for (name, value) in textures.into_iter().zip(p.items("TextureValues")) {
        if !value.text().is_empty() {
            out.textures.entry(name).or_insert_with(|| value.text().into());
        }
    }
    Ok(())
}

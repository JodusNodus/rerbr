//! Developer commands: what the containers and packages hold.
use crate::content::Content;
use crate::package::{Object, Package};
use crate::props::Value;

fn short(v: &Value, depth: usize) -> String {
    let list =
        |v: Vec<String>, all: usize| format!("{all}: {}{}", v.join(", "), if v.len() < all { ", .." } else { "" });
    match v {
        Value::Struct(_) if depth > 4 => "{..}".into(),
        Value::Struct(p) => {
            let all: Vec<String> = p.iter().map(|(n, v)| format!("{n}: {}", short(v, depth + 1))).collect();
            format!("{{{}}}", all.join(", "))
        }
        Value::Array(v) => format!("[{}]", list(v.iter().take(6).map(|v| short(v, depth + 1)).collect(), v.len())),
        Value::Map(v) => {
            let pair = |(k, v): &(Value, Value)| format!("{} = {}", short(k, depth + 1), short(v, depth + 1));
            format!("<{}>", list(v.iter().take(8).map(pair).collect(), v.len()))
        }
        Value::Numbers(b) => format!("{} bytes", b.len()),
        Value::Vertices(v) => format!("{} vertices {:?}", v.len(), v.first()),
        Value::Object(Some(o)) => format!("{o:?}"),
        v => format!("{v:?}"),
    }
}

/// Runs `command` on its own `args`; `open` opens the install the options after them name.
pub fn run(command: &str, args: &[String], open: impl FnOnce() -> Result<Content, String>) -> Result<(), String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match (command, &args[..]) {
        ("ls", [text]) => {
            let content = open()?;
            for path in content.under(text) {
                println!("{path} {}", content.size(content.package(path)?)?);
            }
        }
        ("dump", [path, class @ ..]) => {
            let content = open()?;
            let package = Package::open(&content, path)?;
            for (i, e) in package.exports().iter().enumerate() {
                if class.first().is_some_and(|c| e.class_name() != *c && !e.name.contains(c)) {
                    continue;
                }
                println!("## {i} {} {:?} outer {:?} size {}", e.name, e.class, e.outer, e.size());
                let data = package.data(i)?;
                match package.props(i, &data) {
                    Ok((props, end)) => {
                        props.iter().for_each(|(name, v)| println!("   {name} = {}", short(v, 0)));
                        println!("   left {}: {:02x?}", data.len() - end, &data[end..data.len().min(end + 160)]);
                    }
                    Err(e) => println!("   {e}"),
                }
            }
        }
        ("material", [path]) => {
            let content = open()?;
            let package = Package::open(&content, path)?;
            let m = crate::material::read(&content, Some(&package), &Object::Package((*path).into()))?;
            println!("{} {:?} two sided {} clip {}", m.root, m.blend, m.two_sided, m.clip);
            for (name, path) in &m.textures {
                let size = Package::open(&content, path).and_then(|p| crate::texture::read(&p, 8192));
                println!("  texture {name} = {path} {:?}", size.map(|t| (t.width, t.height, t.format, t.levels.len())));
            }
            m.numbers.iter().for_each(|(n, v)| println!("  number {n} = {v}"));
            m.colours.iter().for_each(|(n, v)| println!("  colour {n} = {v:?}"));
            m.switches.iter().for_each(|(n, v)| println!("  switch {n} = {v}"));
        }
        _ => return Err(format!("unknown command {command}; see help")),
    }
    Ok(())
}

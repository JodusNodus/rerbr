//! The built-in `prime.lsp` table against the retail file.
//!
//! Runs only when `RBR_DATA` points at the extracted install tree, like the
//! other retail tests. The boot must get exactly the same parsed tree from
//! the built-in table as from the retail `Misc/prime.lsp`.

use rbr_formats::{lsp, prime_lsp, rbz};
use std::io::Read as _;

mod common;

#[test]
fn builtin_matches_retail() {
    let Some(dir) = common::data_dir() else {
        return;
    };
    let path = dir.join("Root").join("misc.rbz");
    let mut archive = rbz::open(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut entry = rbz::by_name(&mut archive, "Misc/prime.lsp").expect("Misc/prime.lsp");
    let mut text = String::new();
    entry.read_to_string(&mut text).expect("prime.lsp text");
    let parsed = lsp::parse(&text).expect("retail prime.lsp parses");
    assert_eq!(parsed, prime_lsp::nodes(), "the built-in table matches retail prime.lsp");
}

//! The built-in `prime.lsp` table against the retail file.
//!
//! Runs only when `RBR_DATA` points at the extracted install tree, like the
//! other retail tests. The boot must get exactly the same parsed tree from
//! the built-in table as from the retail `Misc/prime.lsp`.

use rbr_formats::{lsp, prime_lsp, rbz};

use crate::common;

#[test]
fn builtin_matches_retail() {
    let Some(dir) = common::data_dir() else {
        return;
    };
    let path = dir.join("Root").join("misc.rbz");
    let text = String::from_utf8(rbz::read_from(&path, "Misc/prime.lsp").unwrap()).expect("prime.lsp text");
    let parsed = lsp::parse(&text).expect("retail prime.lsp parses");
    assert_eq!(parsed, prime_lsp::nodes(), "the built-in table matches retail prime.lsp");
}

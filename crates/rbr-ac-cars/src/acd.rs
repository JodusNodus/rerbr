//! A car's `data.acd`, read in memory. The container is a list of entries: a name (`i32` length, bytes), an `i32`
//! size and `size` 32-bit words of which only the low byte counts. A plain byte is that byte less the key's byte at
//! the same position (the key repeating from each entry's start). The key is made from the car folder's name.
//! Sources: the layout is what the file shows; the key algorithm is rustyAC's `acd.rs` (MIT OR Apache-2.0,
//! `crates/rustyac-content`), which ports it from the game, rewritten here.

/// Optional header: this `i32`, then one more `i32` (a DLC key, which we do not honour).
const MAGIC: i32 = -1111;

/// Eight numbers 0..255 from the folder name, printed `a-b-c-d-e-f-g-h`. Sums and products wrap in 32 bits; the
/// divisions are signed and truncating. A name that divides by zero has no key. The game reads each character's low
/// byte as a signed byte.
pub fn key_from_name(name: &str) -> Result<String, String> {
    let c: Vec<i32> = name.chars().map(|ch| ch as u32 as u8 as i8 as i32).collect();
    let n = c.len() as i64;
    let at = |i: i64| c[i as usize];
    let zero = || format!("no key can be made from the folder name {name:?}");
    let div = |a: i32, b: i32| a.checked_div(b).ok_or_else(zero);
    let rem = |a: i32, b: i32| a.checked_rem(b).ok_or_else(zero);

    let k1 = c.iter().fold(0i32, |a, &ch| a.wrapping_add(ch));
    let mut k2 = 0i32;
    for i in (0..n - 1).step_by(2) {
        k2 = k2.wrapping_mul(at(i)).wrapping_sub(at(i + 1));
    }
    let mut k3 = 0i32;
    for i in (1..n - 3).step_by(3) {
        k3 = div(k3.wrapping_mul(at(i)), at(i + 1).wrapping_add(0x1b))?
            .wrapping_add((-0x1b_i32).wrapping_sub(at(i - 1)));
    }
    let k4 = (1..n).fold(0x1683i32, |a, i| a.wrapping_sub(at(i)));
    let mut k5 = 0x42i32;
    for i in (1..n - 4).step_by(4) {
        k5 = at(i).wrapping_add(0xf).wrapping_mul(k5);
        k5 = at(i - 1).wrapping_add(0xf).wrapping_mul(k5).wrapping_add(0x16);
    }
    let k6 = (0..n - 2).step_by(2).fold(0x65i32, |a, i| a.wrapping_sub(at(i)));
    let mut k7 = 0xabi32;
    for i in (0..n - 2).step_by(2) {
        k7 = rem(k7, at(i))?;
    }
    let mut k8 = 0xabi32;
    for i in 0..n - 1 {
        k8 = div(k8, at(i))?.wrapping_add(at(i + 1));
    }
    Ok([k1, k2, k3, k4, k5, k6, k7, k8].map(|k| (k & 0xff).to_string()).join("-"))
}

/// The files of a decrypted container, in its order.
pub fn decrypt(container: &[u8], key: &str) -> Result<Vec<(String, Vec<u8>)>, String> {
    let key = key.as_bytes();
    let int = |pos: usize| container.get(pos..pos + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap()));
    let mut pos = if int(0) == Some(MAGIC) { 8 } else { 0 };
    let mut files = Vec::new();
    while pos + 4 <= container.len() {
        let start = pos;
        let cut = || format!("the container is cut short in the entry at byte {start}");
        let len = usize::try_from(int(pos).ok_or_else(cut)?).map_err(|_| cut())?;
        let name = container.get(pos + 4..pos + 4 + len).ok_or_else(cut)?;
        pos += 4 + len;
        let size = usize::try_from(int(pos).ok_or_else(cut)?).map_err(|_| cut())?;
        let stored = container.get(pos + 4..pos + 4 + size * 4).ok_or_else(cut)?;
        pos += 4 + size * 4;
        let plain = stored.chunks_exact(4).enumerate().map(|(i, w)| w[0].wrapping_sub(key[i % key.len()])).collect();
        files.push((String::from_utf8_lossy(name).into_owned(), plain));
    }
    Ok(files)
}

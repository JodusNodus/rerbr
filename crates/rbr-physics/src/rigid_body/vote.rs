//! The contact vote: with no list the call returns 0 and writes nothing. With a list it clears the two outputs
//! and, for each record, adds the impulse pair of a contact hit to them, lanes x, y, z in that order. 1 when a
//! record hits. The contact-list word doubles as the sleep flag.

use super::contact::Impulse;
use super::host::HostUnavailable;
use super::layout::Vec4;

/// The vote's call of the contact worker on record `k` (0-based): the pair on a hit, `None` on a miss.
pub trait ContactVoteHost {
    fn contact(&mut self, k: u32) -> Result<Option<Impulse>, HostUnavailable>;
}

/// The two outputs of a vote over a list (cleared, then summed) and whether a record hit.
/// Named by use: the force pass applies them as the force and the torque.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContactVote {
    pub force: Vec4,
    pub torque: Vec4,
    pub hit: bool,
}

/// `base + delta` in lanes x, y, z; lane w is kept.
fn add3(base: Vec4, delta: Vec4) -> Vec4 {
    Vec4 { x: base.x + delta.x, y: base.y + delta.y, z: base.z + delta.z, w: base.w }
}

/// The vote over the list of `count` records, `None` when the body has no list (no call, no write).
pub fn vote(count: Option<u32>, host: &mut impl ContactVoteHost) -> Result<Option<ContactVote>, HostUnavailable> {
    let Some(count) = count else {
        return Ok(None);
    };
    let mut out = ContactVote::default();
    for k in 0..count {
        if let Some(i) = host.contact(k)? {
            out.force = add3(out.force, i.force);
            out.torque = add3(out.torque, i.torque);
            out.hit = true;
        }
    }
    Ok(Some(out))
}

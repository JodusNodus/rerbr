//! The car's body slots: where its wheels, hinged bodies and mounted bodies sit in the car object
//! (`CCar`'s lists at +0x470..), as plain address arithmetic. Defined here with the entity table
//! that reads them; `rbr-physics`'s `car_body::layout` re-exports them.

/// The slot of wheel `i` (+0x480 + 4 i): `Vf6cx` clears it when the wheel is done.
pub fn hinged_slot(car: u32, i: u32) -> u32 {
    car + 0x480 + 4 * i
}

/// The address of `m_wheels[i]` (+0x470 + 4 i), the car's wheel list (`wheel` reads it).
pub fn wheel_list_at(car: u32, i: u32) -> u32 {
    car + 0x470 + 4 * i
}

/// The slot of rigid body `i` (+0x490 + 4 i), which `Vf6cx` steps and clears.
pub fn mounted_slot(car: u32, i: u32) -> u32 {
    car + 0x490 + 4 * i
}

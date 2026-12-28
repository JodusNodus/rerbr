//! Supported wheel lock devices.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Logitech,
    Thrustmaster,
    Simucube,
    OpenFfb,
    InnerTesting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Device {
    pub name: &'static str,
    pub vendor_id: u16,
    pub product_ids: &'static [u16],
    pub min_degrees: u16,
    pub max_degrees: u16,
    pub protocol: Protocol,
}

const LOGITECH: &[Device] = &[
    Device {
        name: "Logitech G25",
        vendor_id: 0x046D,
        product_ids: &[0xC299],
        min_degrees: 40,
        max_degrees: 900,
        protocol: Protocol::Logitech,
    },
    Device {
        name: "Logitech G27",
        vendor_id: 0x046D,
        product_ids: &[0xC29B],
        min_degrees: 40,
        max_degrees: 900,
        protocol: Protocol::Logitech,
    },
    Device {
        name: "Logitech Driving Force GT",
        vendor_id: 0x046D,
        product_ids: &[0xC29A],
        min_degrees: 40,
        max_degrees: 900,
        protocol: Protocol::Logitech,
    },
    Device {
        name: "Logitech G29",
        vendor_id: 0x046D,
        product_ids: &[0xC24F],
        min_degrees: 40,
        max_degrees: 900,
        protocol: Protocol::Logitech,
    },
    Device {
        name: "Logitech G920",
        vendor_id: 0x046D,
        product_ids: &[0xC262],
        min_degrees: 40,
        max_degrees: 900,
        protocol: Protocol::Logitech,
    },
    Device {
        name: "Logitech G923",
        vendor_id: 0x046D,
        product_ids: &[0xC266, 0xC26E],
        min_degrees: 40,
        max_degrees: 900,
        protocol: Protocol::Logitech,
    },
];

const THRUSTMASTER: &[Device] = &[
    Device {
        name: "Thrustmaster T500RS",
        vendor_id: 0x044F,
        product_ids: &[0xB65E],
        min_degrees: 40,
        max_degrees: 1080,
        protocol: Protocol::Thrustmaster,
    },
    Device {
        name: "Thrustmaster T150",
        vendor_id: 0x044F,
        product_ids: &[0xB677],
        min_degrees: 40,
        max_degrees: 1080,
        protocol: Protocol::Thrustmaster,
    },
    Device {
        name: "Thrustmaster T300RS",
        vendor_id: 0x044F,
        product_ids: &[0xB66E],
        min_degrees: 40,
        max_degrees: 1080,
        protocol: Protocol::Thrustmaster,
    },
    Device {
        name: "Thrustmaster T-GT",
        vendor_id: 0x044F,
        product_ids: &[0xB684],
        min_degrees: 40,
        max_degrees: 1080,
        protocol: Protocol::Thrustmaster,
    },
    Device {
        name: "Thrustmaster TX",
        vendor_id: 0x044F,
        product_ids: &[0xB669],
        min_degrees: 40,
        max_degrees: 1080,
        protocol: Protocol::Thrustmaster,
    },
    Device {
        name: "Thrustmaster TMX",
        vendor_id: 0x044F,
        product_ids: &[0xB67F],
        min_degrees: 40,
        max_degrees: 1080,
        protocol: Protocol::Thrustmaster,
    },
    Device {
        name: "Thrustmaster TS-XW Racer",
        vendor_id: 0x044F,
        product_ids: &[0xB692],
        min_degrees: 40,
        max_degrees: 1080,
        protocol: Protocol::Thrustmaster,
    },
    Device {
        name: "Thrustmaster TS-PC Racer",
        vendor_id: 0x044F,
        product_ids: &[0xB689],
        min_degrees: 40,
        max_degrees: 1080,
        protocol: Protocol::Thrustmaster,
    },
    Device {
        name: "Thrustmaster F1",
        vendor_id: 0x044F,
        product_ids: &[0xB662],
        min_degrees: 40,
        max_degrees: 1080,
        protocol: Protocol::Thrustmaster,
    },
    Device {
        name: "Thrustmaster Ferrari F1 Advanced",
        vendor_id: 0x044F,
        product_ids: &[0xB66B],
        min_degrees: 40,
        max_degrees: 1080,
        protocol: Protocol::Thrustmaster,
    },
    Device {
        name: "Thrustmaster Ferrari F1 Advanced 2",
        vendor_id: 0x044F,
        product_ids: &[0xB66F],
        min_degrees: 40,
        max_degrees: 1080,
        protocol: Protocol::Thrustmaster,
    },
    Device {
        name: "Thrustmaster Ferrari F1 TS-PC Racer",
        vendor_id: 0x044F,
        product_ids: &[0xB68A],
        min_degrees: 40,
        max_degrees: 1080,
        protocol: Protocol::Thrustmaster,
    },
    Device {
        name: "Thrustmaster TSPC Racer (Advanced Mode)",
        vendor_id: 0x044F,
        product_ids: &[0xB696],
        min_degrees: 40,
        max_degrees: 1080,
        protocol: Protocol::Thrustmaster,
    },
];

const SIMUCUBE: &[Device] = &[Device {
    name: "SimuCUBE",
    vendor_id: 0x16D0,
    product_ids: &[0x0D5A, 0x0D5F, 0x0D60, 0x0D61, 0x0D66],
    min_degrees: 40,
    max_degrees: 65535,
    protocol: Protocol::Simucube,
}];

const OPENFFB: &[Device] = &[Device {
    name: "Open FFBoard",
    vendor_id: 0x1209,
    product_ids: &[0xFFB0],
    min_degrees: 40,
    max_degrees: 32767,
    protocol: Protocol::OpenFfb,
}];

const INNERTESTING: &[Device] = &[Device {
    name: "InnerTesting",
    vendor_id: 0x0EB7,
    product_ids: &[
        0x0001, 0x0004, 0x0005, 0x0006, 0x0007, 0x0020, 0x0011, 0x0E03, 0x0112, 0x280B, 0x1102, 0x280A, 0x050C,
    ],
    min_degrees: 40,
    max_degrees: 2520,
    protocol: Protocol::InnerTesting,
}];

pub fn product_guid(vendor: u16, product: u16) -> String {
    format!("{product:04X}{vendor:04X}-0000-0000-0000-504944564944")
}

pub fn find(vendor: u16, product: u16) -> Option<Device> {
    LOGITECH
        .iter()
        .chain(THRUSTMASTER)
        .chain(SIMUCUBE)
        .chain(OPENFFB)
        .chain(INNERTESTING)
        .copied()
        .find(|d| d.vendor_id == vendor && d.product_ids.contains(&product))
        .or_else(|| (vendor == 0x0EB7).then(|| INNERTESTING[0]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_devices_by_usb_id() {
        assert_eq!(find(0x046D, 0xC299).unwrap().name, "Logitech G25");
        assert_eq!(find(0x044F, 0xB692).unwrap().name, "Thrustmaster TS-XW Racer");
        assert_eq!(find(0x044F, 0xB68A).unwrap().name, "Thrustmaster Ferrari F1 TS-PC Racer");
        assert_eq!(find(0x044F, 0xB677).unwrap().name, "Thrustmaster T150");
        assert_eq!(find(0x046D, 0xC26E).unwrap().name, "Logitech G923");
        assert_eq!(find(0x16D0, 0x0D61).unwrap().name, "SimuCUBE");
        assert_eq!(find(0x1209, 0xFFB0).unwrap().name, "Open FFBoard");
        assert_eq!(find(0x0EB7, 0x0005).unwrap().name, "InnerTesting");
        assert!(find(0x0000, 0x0000).is_none());
    }

    #[test]
    fn guid_matches_vid_pid() {
        let d = find(0x046D, 0xC24F).unwrap();
        assert_eq!(product_guid(d.vendor_id, d.product_ids[0]), "C24F046D-0000-0000-0000-504944564944");
    }

    #[test]
    fn ranges() {
        for d in LOGITECH.iter() {
            assert_eq!((d.min_degrees, d.max_degrees), (40, 900), "{}", d.name);
        }
        for d in THRUSTMASTER.iter() {
            assert_eq!((d.min_degrees, d.max_degrees), (40, 1080), "{}", d.name);
        }
        for d in SIMUCUBE.iter() {
            assert_eq!((d.min_degrees, d.max_degrees), (40, 65535), "{}", d.name);
        }
    }
}

//! Wheel hardware lock: set a supported wheel's physical lock-to-lock rotation.
//!
//! The device is identified by USB vendor/product (DirectInput product GUID). The selected steering
//! rotation is clamped to the device's supported range and sent using the device's protocol.

mod devices;
mod protocol;
mod registry;

pub use registry::Device;

/// DirectInput product GUID for a USB `vendor`/`product` pair.
pub fn product_guid(vendor: u16, product: u16) -> String {
    registry::product_guid(vendor, product)
}

/// Whether a USB device is supported.
pub fn is_supported(vendor: u16, product: u16) -> bool {
    registry::find(vendor, product).is_some()
}

/// Apply `degrees` lock-to-lock rotation to a supported USB device.
///
/// Returns the applied (clamped) degrees, or `None` when the device is not supported or the
/// command could not be sent.
pub fn apply_for_device(vendor: u16, product: u16, degrees: u16) -> Option<u16> {
    let device = registry::find(vendor, product)?;
    let applied = degrees.clamp(device.min_degrees, device.max_degrees);
    let ok = match device.protocol {
        registry::Protocol::Logitech => devices::logitech_set_range(applied),
        registry::Protocol::Thrustmaster => {
            let msg = protocol::thrustmaster_command(applied);
            devices::write_vendor_product(device.vendor_id, device.product_ids, &msg)
        }
        registry::Protocol::Simucube => {
            let msg = protocol::simucube_angle_command(applied);
            devices::write_vendor_product(device.vendor_id, device.product_ids, &msg)
        }
        registry::Protocol::OpenFfb => {
            let msg = protocol::openffb_angle_command(applied);
            devices::write_vendor_product(device.vendor_id, device.product_ids, &msg)
        }
        registry::Protocol::InnerTesting => {
            let (a, b, c) = protocol::innertesting_commands(applied);
            devices::write_vendor_product(device.vendor_id, device.product_ids, &a)
                && devices::write_vendor_product(device.vendor_id, device.product_ids, &b)
                && devices::write_vendor_product(device.vendor_id, device.product_ids, &c)
        }
    };
    ok.then_some(applied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_guid_format() {
        assert_eq!(product_guid(0x046D, 0xC29B), "C29B046D-0000-0000-0000-504944564944");
        assert_eq!(product_guid(0x044F, 0xB692), "B692044F-0000-0000-0000-504944564944");
    }

    #[test]
    fn known_devices_are_supported() {
        assert!(is_supported(0x046D, 0xC29B)); // G27
        assert!(is_supported(0x044F, 0xB692)); // TS-XW
        assert!(is_supported(0x16D0, 0x0D5A)); // SimuCUBE
        assert!(!is_supported(0x0000, 0x0000));
    }

    #[test]
    fn unsupported_device_returns_none() {
        assert_eq!(apply_for_device(0x0000, 0x0000, 900), None);
    }
}

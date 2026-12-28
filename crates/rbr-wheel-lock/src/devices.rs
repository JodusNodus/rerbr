//! Device I/O for wheel lock commands.

/// Set Logitech wheel operating range (degrees) via Logitech Steering Wheel SDK.
/// Returns `true` when the SDK accepted the range.
pub fn logitech_set_range(degrees: u16) -> bool {
    logitech_sdk::set_operating_range(degrees as i32)
}

/// Write `message` to all matching HID devices for `vendor_id`/`product_ids`.
/// Returns `true` when at least one device accepted the write.
pub fn write_vendor_product(vendor_id: u16, product_ids: &[u16], message: &[u8]) -> bool {
    #[cfg(windows)]
    {
        windows_hid::write_matching(vendor_id, product_ids, message)
    }
    #[cfg(not(windows))]
    {
        let _ = (vendor_id, product_ids, message);
        false
    }
}

#[cfg(windows)]
mod windows_hid {
    use std::mem::size_of;
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
        SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA,
        SP_DEVICE_INTERFACE_DETAIL_DATA_W, SP_DEVINFO_DATA,
    };
    use windows::Win32::Devices::HumanInterfaceDevice::{HidD_GetAttributes, HidD_GetHidGuid, HIDD_ATTRIBUTES};
    use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, WriteFile, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };

    struct Dev {
        vendor_id: u16,
        product_id: u16,
        path: Vec<u16>,
    }

    unsafe fn open_device(path: &[u16], write: bool) -> Option<HANDLE> {
        let access = if write { (GENERIC_READ | GENERIC_WRITE).0 } else { 0 };
        let handle = CreateFileW(
            windows::core::PCWSTR(path.as_ptr()),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
        .ok()?;
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        Some(handle)
    }

    unsafe fn enumerate() -> Vec<Dev> {
        let guid = HidD_GetHidGuid();
        let devs = match SetupDiGetClassDevsW(Some(&guid), None, None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE) {
            Ok(d) => d,
            Err(_) => return Vec::new(),
        };
        let mut out = Vec::new();
        let mut index = 0u32;
        loop {
            let mut iface =
                SP_DEVICE_INTERFACE_DATA { cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
            if SetupDiEnumDeviceInterfaces(devs, None, &guid, index, &mut iface).is_err() {
                break;
            }
            index += 1;
            let mut needed = 0u32;
            let _ = SetupDiGetDeviceInterfaceDetailW(devs, &iface, None, 0, Some(&mut needed), None);
            if needed == 0 {
                continue;
            }
            let mut buf = vec![0u8; needed as usize];
            let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            let mut devinfo = SP_DEVINFO_DATA { cbSize: size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
            if SetupDiGetDeviceInterfaceDetailW(devs, &iface, Some(detail), needed, None, Some(&mut devinfo)).is_err() {
                continue;
            }
            let path_ptr = (*detail).DevicePath.as_ptr();
            let mut len = 0usize;
            while *path_ptr.add(len) != 0 {
                len += 1;
            }
            let path: Vec<u16> = std::slice::from_raw_parts(path_ptr, len + 1).to_vec();
            let Some(handle) = open_device(&path, false) else { continue };
            let mut attrs = HIDD_ATTRIBUTES { Size: size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
            let ok = HidD_GetAttributes(handle, &mut attrs);
            let _ = CloseHandle(handle);
            if ok {
                out.push(Dev { vendor_id: attrs.VendorID, product_id: attrs.ProductID, path });
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(devs);
        out
    }

    pub fn write_matching(vendor_id: u16, product_ids: &[u16], message: &[u8]) -> bool {
        let mut any = false;
        for dev in unsafe { enumerate() } {
            if dev.vendor_id != vendor_id || !product_ids.contains(&dev.product_id) {
                continue;
            }
            unsafe {
                let Some(handle) = open_device(&dev.path, true) else { continue };
                let mut written = 0u32;
                let ok = WriteFile(handle, Some(message), Some(&mut written), None).is_ok();
                let _ = CloseHandle(handle);
                if ok {
                    any = true;
                }
            }
        }
        any
    }
}

#[cfg(windows)]
mod logitech_sdk {
    use std::sync::OnceLock;
    use windows::core::PCWSTR;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    type BoolFn = unsafe extern "system" fn() -> bool;
    type InitFn = unsafe extern "system" fn(bool) -> bool;
    type SetRangeFn = unsafe extern "system" fn(i32, i32) -> bool;

    struct Sdk {
        init: InitFn,
        update: BoolFn,
        set_range: SetRangeFn,
    }

    unsafe fn load(name: &str) -> Option<Sdk> {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let lib = LoadLibraryW(PCWSTR(wide.as_ptr())).ok()?;
        let p = |n: &[u8]| GetProcAddress(lib, windows::core::PCSTR(n.as_ptr()));
        let init = std::mem::transmute::<unsafe extern "system" fn() -> isize, InitFn>(p(b"LogiSteeringInitialize\0")?);
        let update = std::mem::transmute::<unsafe extern "system" fn() -> isize, BoolFn>(p(b"LogiUpdate\0")?);
        let set_range =
            std::mem::transmute::<unsafe extern "system" fn() -> isize, SetRangeFn>(p(b"LogiSetOperatingRange\0")?);
        Some(Sdk { init, update, set_range })
    }

    fn sdk() -> Option<&'static Sdk> {
        static SDK: OnceLock<Option<Sdk>> = OnceLock::new();
        SDK.get_or_init(|| unsafe {
            // Prefer 64-bit wrapper; do not load legacy x86 DLL in a 64-bit process.
            load("LogitechSteeringWheelEnginesWrapper.dll").or_else(|| load("LogitechSteeringWheel.dll"))
        })
        .as_ref()
    }

    pub fn set_operating_range(value: i32) -> bool {
        let Some(sdk) = sdk() else { return false };
        unsafe {
            let _ = (sdk.init)(false);
            let mut ok = false;
            for i in 0..4 {
                ok |= (sdk.set_range)(i, value);
            }
            let _ = (sdk.update)();
            ok
        }
    }
}

#[cfg(not(windows))]
mod logitech_sdk {
    pub fn set_operating_range(_value: i32) -> bool {
        false
    }
}

//! Named callees selected by the NGP adapter. No executable instructions are decoded for dispatch.

/// Functions NGP replaces.
#[derive(Clone, Copy)]
pub(crate) enum Call {
    DriveLineSample,
}

impl Call {
    /// NGP's address of the function (1.02's address is never called: NGP replaces every one outright).
    pub(crate) fn address(self) -> u32 {
        let ngp = match self {
            Self::DriveLineSample => 0x10015fc0,
        };
        super::at(ngp).expect("hooked only with NGP")
    }
}

//! Named callees selected by the NGP adapter. No executable instructions are decoded for dispatch.

/// Functions NGP replaces, and signal wrappers whose host preserves the original fan-out.
#[derive(Clone, Copy)]
pub(crate) enum Call {
    DriveLineSample,
    BodyEvent,
    BrakeWall,
    CarProblem,
    EngineNoise,
    Exhaust,
    TyreNoise,
    Retire,
    StandStill,
    DamperSignal,
    TyreParticles,
}

impl Call {
    /// NGP's address of the function (1.02's address is never called: NGP replaces every one outright).
    pub(crate) fn address(self) -> u32 {
        let ngp = match self {
            Self::DriveLineSample => 0x10015fc0,
            Self::BodyEvent => 0x100edbf0,
            Self::BrakeWall => 0x100ed470,
            Self::CarProblem => 0x100ed8a0,
            Self::EngineNoise => 0x100ee000,
            Self::Exhaust => 0x100ee0f0,
            Self::TyreNoise => 0x100ee970,
            Self::Retire => 0x100ee6e0,
            Self::StandStill => 0x100eda50,
            Self::DamperSignal => 0x100edb20,
            Self::TyreParticles => 0x1005f8a0,
        };
        super::at(ngp).expect("hooked only with NGP")
    }
}

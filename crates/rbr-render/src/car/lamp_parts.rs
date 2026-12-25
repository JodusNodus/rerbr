//! Which of a model's car-parts light options are mounted (`rbr_formats::rsf::night_options`), and the player's choice
//! of when the car wears its lamp pod (ours, `viewer --light-pod`).

/// The light options a car is loaded with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LampParts {
    /// None: the model as installed.
    Installed,
    /// The headlights' alone.
    Headlights,
    /// The headlights' and the extras: the pods and extra lamps.
    All,
}

/// Whether the car's lamps light the stage.
impl From<bool> for LampParts {
    fn from(lit: bool) -> LampParts {
        LightPod::Auto.parts(lit)
    }
}

/// When the car wears its pod and extra lamps. Mounted they are lit by the headlights' switch, by day as at night.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LightPod {
    /// On a stage the lamps light.
    #[default]
    Auto,
    On,
    Off,
}

impl LightPod {
    pub const ALL: [LightPod; 3] = [LightPod::Auto, LightPod::On, LightPod::Off];

    /// The choice of this [`LightPod::name`].
    pub fn parse(text: &str) -> Option<LightPod> {
        LightPod::ALL.into_iter().find(|pod| pod.name() == text)
    }

    pub fn name(self) -> &'static str {
        match self {
            LightPod::Auto => "auto",
            LightPod::On => "on",
            LightPod::Off => "off",
        }
    }

    /// The options mounted on a stage, `lit` when the car's lamps light it.
    pub fn parts(self, lit: bool) -> LampParts {
        match (self, lit) {
            (LightPod::On, _) | (LightPod::Auto, true) => LampParts::All,
            (LightPod::Off, true) => LampParts::Headlights,
            (_, false) => LampParts::Installed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pod_goes_on_by_the_stages_light_or_the_players_choice() {
        let parts = |lit| LightPod::ALL.map(|pod| pod.parts(lit));
        assert_eq!(parts(false), [LampParts::Installed, LampParts::All, LampParts::Installed]);
        assert_eq!(parts(true), [LampParts::All, LampParts::All, LampParts::Headlights]);
        assert_eq!([true, false].map(LampParts::from), [LampParts::All, LampParts::Installed]);
        assert_eq!(LightPod::ALL.map(|pod| LightPod::parse(pod.name())), LightPod::ALL.map(Some));
    }
}

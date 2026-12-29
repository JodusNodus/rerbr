//! A drive: its frames ([`Sample`]) with the drive time at the end of each, read from an `rbr-recording` file or taken
//! from a live process's answers.

use glam::Vec3;
use rbr_recording::car::{Assist, Body};
use rbr_recording::clock::StepClock;
use rbr_recording::input::Payload;
use rbr_recording::pose::{CarPose, WheelPose};
use rbr_recording::{Frames, WHEELS};

/// One frame's car and wheel state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    /// The step counter after the frame (`post`).
    pub step: u32,
    pub car: CarPose,
    pub wheels: [WheelPose; WHEELS],
    /// The control payload fed to the step, as floats: throttle, brake, handbrake, clutch and steering (positive to
    /// the right) in words 0 to 4 (`crate::live`).
    pub control: [f32; 8],
    /// The car's position along the stage's driveline ([`Body::track`], `rbr_gameplay::driveline`).
    pub track: f32,
    /// The outside assistance; while it holds the controls the driver ignores them (`OnCarControl`'s gate).
    pub assist: Assist,
    /// How far the driver's seat lets them swing ([`Body::shake`]), body frame, m. [`CAMERA_SHAKE`] is the views'
    /// (`crate::views::Mount::shaken`), and `characters::incar::lean` leans the driver by all five.
    pub shake: [Vec3; 5],
    /// The brake the drive was given ([`Body::brake_lamp`]): the lamps light above 0.1 (`CCarLightSystem::Set1e40`, in
    /// the same VCU calls).
    pub brake_lamp: f32,
}

impl Sample {
    /// The frame that ended at `step` with the car at `body`, driven by `control`.
    fn new(step: u32, body: &Body, control: [f32; 8]) -> Sample {
        Sample {
            step,
            car: body.pose,
            wheels: body.wheels,
            control,
            track: body.track,
            assist: body.assist,
            shake: body.shake.map(Vec3::from),
            brake_lamp: body.brake_lamp,
        }
    }
}

/// The shake vector the in-car views take: `CSigIncarShake` +0x30, the seat spring host's `+0x70`.
pub const CAMERA_SHAKE: usize = 2;

/// Frames with the drive time at the end of each.
#[derive(Debug, Clone, PartialEq)]
pub struct Drive {
    pub(super) samples: Vec<Sample>,
    pub(super) ends: Vec<f64>,
    /// The payload periods each frame stands for (a live frame of several, `rbr_recording::input::Input::frames`; 1
    /// for a recording's).
    pub(super) periods: Vec<u32>,
    /// What a step of the frames' counters is ([`StepClock`]: 1.02's unless a live NGP run says otherwise).
    pub(super) clock: StepClock,
    /// The model's origin in the car's frame ([`Body::root`]); a recording has none.
    pub(super) root: Option<Vec3>,
}

impl Drive {
    /// The one frame of a live answer ([`crate::live`]): `substeps` of `clock` over `periods` payload periods, which
    /// left the car at `body` after `step`.
    pub fn of_frame(
        body: &Body,
        control: [f32; 8],
        (step, substeps, periods): (u32, u32, u32),
        clock: StepClock,
    ) -> Drive {
        Drive {
            samples: vec![Sample::new(step, body, control)],
            ends: vec![clock.seconds(u64::from(substeps))],
            periods: vec![periods],
            clock,
            root: body.root.map(Vec3::from),
        }
    }

    /// Reads every frame of a recording file's bytes (1.02 steps).
    pub fn parse(bytes: &[u8]) -> Result<Drive, String> {
        let clock = StepClock::default();
        let mut samples = Vec::new();
        let mut ends = Vec::new();
        let mut periods = Vec::new();
        let mut substeps = 0u64;
        for frame in Frames::new(bytes) {
            let frame = frame.map_err(|e| e.to_string())?;
            let body = Body::of_frame(&frame).ok_or("car or wheel block too short")?;
            substeps += u64::from(frame.substeps);
            ends.push(clock.seconds(substeps));
            periods.push(Payload::read(&frame.control).map_or(1, |p| p.periods()));
            samples.push(Sample::new(frame.post, &body, frame.control_f32s()));
        }
        if samples.is_empty() {
            return Err("the recording has no frames".to_owned());
        }
        Ok(Drive { samples, ends, periods, clock, root: None })
    }

    /// Adds `more`'s frames after this drive's last (the live mode's frames as they come).
    pub fn extend(&mut self, more: Drive) {
        let end = self.ends.last().copied().unwrap_or(0.0);
        self.ends.extend(more.ends.iter().map(|e| e + end));
        self.periods.extend(more.periods);
        self.samples.extend(more.samples);
    }

    /// Every frame with the drive time at its end, in order.
    pub fn samples(&self) -> &[Sample] {
        &self.samples
    }

    pub fn frames(&self) -> impl Iterator<Item = (f64, &Sample)> + '_ {
        self.ends.iter().copied().zip(&self.samples)
    }

    /// The mean tyre centre of wheel `k` over the drive: its rest place in the car frame.
    pub(super) fn mean_centre(&self, k: usize) -> Vec3 {
        let sum: Vec3 = self.samples.iter().map(|s| Vec3::from(s.wheels[k].centre())).sum();
        sum / self.samples.len() as f32
    }
}

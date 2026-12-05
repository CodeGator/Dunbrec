//! Where the live simulation has got to, and what belongs to one run of it.

use dunbrec_sim::Sample;

use crate::earphones::EarMeter;
use crate::leds::LedMeter;
use crate::live::LiveSim;
use crate::ratings::RatingMeter;
use crate::speakers::SpeakerMeter;

/// The live simulation of the active circuit: always exactly one of these.
pub(super) enum Simulation {
    /// Nothing is running. `why` says why a run could not start, or why the
    /// last one stopped by itself.
    Stopped { why: Option<String> },
    /// Run was pressed and sketches are being built first.
    Building {
        /// Whether the simulation is then to start paused.
        start_paused: bool,
    },
    /// Running, or paused part way.
    Running(Box<Run>),
}

impl Default for Simulation {
    fn default() -> Self {
        Self::Stopped { why: None }
    }
}

impl Simulation {
    /// Stopped, for the reason `why`.
    pub(super) fn failed(why: impl Into<String>) -> Self {
        Self::Stopped {
            why: Some(why.into()),
        }
    }

    /// The run in progress, if there is one.
    pub(super) fn run(&self) -> Option<&Run> {
        match self {
            Self::Running(run) => Some(run),
            _ => None,
        }
    }

    pub(super) fn sim(&self) -> Option<&LiveSim> {
        self.run().map(|run| &run.sim)
    }

    pub(super) fn sim_mut(&mut self) -> Option<&mut LiveSim> {
        match self {
            Self::Running(run) => Some(&mut run.sim),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(super) fn is_building(&self) -> bool {
        matches!(self, Self::Building { .. })
    }

    /// Why the simulation could not start or stopped, if there is a reason.
    pub(super) fn error(&self) -> Option<&str> {
        match self {
            Self::Stopped { why } => why.as_deref(),
            _ => None,
        }
    }
}

/// One run: the simulation, and everything that is true only of it. All of it
/// goes when the run does.
pub(super) struct Run {
    pub(super) sim: LiveSim,
    /// Simulated seconds per real second it was last told to run.
    pub(super) speed: f64,
    /// The longest step it was last told to take (s).
    pub(super) max_step: f64,
    /// The document generation it reflects.
    pub(super) generation: u64,
    /// How far it has got (s).
    pub(super) time: f64,
    /// The fraction of the chosen speed it manages.
    pub(super) keeping_up: f64,
    pub(super) latest: Option<Sample>,
    /// The microcontroller pins that have carried too much, as `U1:D9`.
    pub(super) overloads: Vec<(String, f64)>,
    /// How much current each LED looks to carry.
    pub(super) led_meter: LedMeter,
    /// The power reaching each speaker.
    pub(super) speaker_meter: SpeakerMeter,
    /// What reaches each earphone.
    pub(super) ear_meter: EarMeter,
    /// Parts used beyond what they are made for.
    pub(super) rating_meter: RatingMeter,
}

impl Run {
    /// A run of `sim` that has only just started.
    pub(super) fn new(sim: LiveSim, speed: f64, max_step: f64, generation: u64) -> Self {
        Self {
            led_meter: LedMeter::new(&sim.netlist),
            speaker_meter: SpeakerMeter::new(&sim.netlist),
            ear_meter: EarMeter::new(&sim.netlist),
            rating_meter: RatingMeter::new(&sim.netlist),
            sim,
            speed,
            max_step,
            generation,
            time: 0.0,
            keeping_up: 1.0,
            latest: None,
            overloads: Vec::new(),
        }
    }

    /// Take one sample into the meters, and keep it as the latest.
    pub(super) fn take(&mut self, sample: Sample) {
        self.led_meter.add(&sample, self.speed);
        self.speaker_meter.add(&sample);
        self.ear_meter.add(&sample);
        self.rating_meter.add(&sample);
        self.latest = Some(sample);
    }
}

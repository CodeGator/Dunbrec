//! Warnings about parts used beyond what they are made for, in a running
//! circuit: an electrolytic capacitor backwards or over its voltage, and a
//! connector's supply asked for more current than it is made for. A fuse that
//! has blown is told of here too: the simulator opens it at the same moment,
//! working from the same [`FuseHeat`].

use std::collections::HashMap;

use dunbrec_core::units::format_value;
use dunbrec_core::{ComponentId, ComponentKind, FuseHeat, Netlist, NodeId, Plug};
use dunbrec_sim::Sample;

use crate::leds::Trace;

/// What an electrolytic capacitor stands backwards without harm (V).
const REVERSE: f64 = 1.0;
/// The stretch of simulated time a supply's current is averaged over, so that
/// charging a capacitor at the start is not taken for an overload (s).
const WINDOW: f64 = 0.040;

#[derive(Debug)]
enum Watch {
    Capacitor {
        nodes: [NodeId; 2],
        rating: f64,
    },
    Fuse {
        nodes: [NodeId; 2],
        rating: f64,
        r_on: f64,
        heat: FuseHeat,
        /// The time of the sample before.
        last: Option<f64>,
    },
    Supply {
        nodes: [NodeId; 2],
        volts: f64,
        ohms: f64,
        rating: f64,
        current: Trace,
    },
}

#[derive(Debug, Default)]
pub(crate) struct RatingMeter {
    watched: Vec<(ComponentId, Watch)>,
    /// What has been wrong with a capacitor stays said: it is damaged.
    damaged: HashMap<ComponentId, String>,
}

impl RatingMeter {
    pub(crate) fn new(netlist: &Netlist) -> Self {
        let mut watched = Vec::new();
        for e in &netlist.elements {
            let supply = |a: usize, volts, ohms, rating| Watch::Supply {
                nodes: [e.nodes[a], e.nodes[a + 1]],
                volts,
                ohms,
                rating,
                current: Trace::default(),
            };
            match e.kind {
                ComponentKind::Electrolytic { rating, .. } => {
                    let nodes = [e.nodes[0], e.nodes[1]];
                    watched.push((e.component, Watch::Capacitor { nodes, rating }));
                }
                ComponentKind::Fuse { rating, r_on } => watched.push((
                    e.component,
                    Watch::Fuse {
                        nodes: [e.nodes[0], e.nodes[1]],
                        rating,
                        r_on,
                        heat: FuseHeat::default(),
                        last: None,
                    },
                )),
                ComponentKind::Connector {
                    plug:
                        Plug::Supply {
                            volts,
                            ohms,
                            rating,
                        },
                    ..
                } => watched.push((e.component, supply(0, volts, ohms, rating))),
                ComponentKind::Connector {
                    plug:
                        Plug::Split {
                            volts,
                            ohms,
                            rating,
                        },
                    ..
                } => {
                    watched.push((e.component, supply(0, volts, ohms, rating)));
                    watched.push((e.component, supply(1, volts, ohms, rating)));
                }
                _ => {}
            }
        }
        Self {
            watched,
            damaged: HashMap::new(),
        }
    }

    /// Take in one time point.
    pub(crate) fn add(&mut self, sample: &Sample) {
        let across = |[a, b]: [NodeId; 2]| {
            let v = |n: NodeId| sample.voltages.get(n.0).copied().unwrap_or(0.0);
            v(a) - v(b)
        };
        for (id, watch) in &mut self.watched {
            match watch {
                Watch::Capacitor { nodes, rating } => {
                    let v = across(*nodes);
                    if v < -REVERSE {
                        self.damaged
                            .entry(*id)
                            .or_insert_with(|| "backwards".into());
                    } else if v > *rating {
                        self.damaged
                            .entry(*id)
                            .or_insert_with(|| format!("over {}", format_value(*rating, "V")));
                    }
                }
                Watch::Fuse {
                    nodes,
                    rating,
                    r_on,
                    heat,
                    last,
                } => {
                    let dt = last.map_or(0.0, |t| sample.time - t);
                    *last = Some(sample.time);
                    if heat.add(across(*nodes) / *r_on, *rating, dt) {
                        self.damaged.entry(*id).or_insert_with(|| "blown".into());
                    }
                }
                Watch::Supply {
                    nodes,
                    volts,
                    ohms,
                    current,
                    ..
                } => current.add(sample.time, (*volts - across(*nodes)) / *ohms, WINDOW),
            }
        }
    }

    /// What to say beside each part that is being ill used.
    pub(crate) fn warnings(&self) -> HashMap<ComponentId, String> {
        let mut out = self.damaged.clone();
        for (id, watch) in &self.watched {
            if let Watch::Supply {
                rating, current, ..
            } = watch
                && !current.is_empty()
                && current.average().abs() > *rating
            {
                out.insert(
                    *id,
                    format!("{} - too much", format_value(current.average().abs(), "A")),
                );
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dunbrec_core::{ConnectorForm, NetlistBuilder};

    fn at(time: f64, voltage: f64) -> Sample {
        Sample {
            time,
            voltages: vec![0.0, voltage],
            currents: Vec::new(),
            lamps: Vec::new(),
            relays: Vec::new(),
        }
    }

    #[test]
    fn a_capacitor_backwards_or_over_its_rating_is_warned_about() {
        let cap = ComponentKind::Electrolytic {
            capacitance: 1e-4,
            rating: 16.0,
            initial_voltage: None,
        };
        let netlist = NetlistBuilder::new()
            .element("C1", cap, &["a", "0"])
            .build();
        let id = netlist.elements[0].component;
        for (volts, said) in [(12.0, None), (-0.5, None), (-2.0, Some("backwards"))] {
            let mut meter = RatingMeter::new(&netlist);
            meter.add(&at(0.0, volts));
            assert_eq!(meter.warnings().get(&id).map(String::as_str), said);
        }
        let mut meter = RatingMeter::new(&netlist);
        meter.add(&at(0.0, 20.0));
        // Once harmed, it stays said.
        meter.add(&at(0.001, 5.0));
        assert!(meter.warnings()[&id].starts_with("over "));
    }

    #[test]
    fn a_fuse_is_said_to_be_blown_once_it_has_carried_too_much_too_long() {
        let fuse = ComponentKind::Fuse {
            rating: 1.0,
            r_on: 0.1,
        };
        let netlist = NetlistBuilder::new()
            .element("FU1", fuse, &["a", "0"])
            .build();
        let id = netlist.elements[0].component;
        // 0.05 V across 0.1 Ω is half its rating; 0.3 V is three times.
        let mut meter = RatingMeter::new(&netlist);
        for i in 0..1000 {
            meter.add(&at(f64::from(i) * 0.001, 0.05));
        }
        assert!(meter.warnings().is_empty());
        for i in 1000..1500 {
            meter.add(&at(f64::from(i) * 0.001, 0.3));
        }
        assert_eq!(meter.warnings()[&id], "blown");
        // Blown stays blown.
        meter.add(&at(2.0, 0.0));
        assert_eq!(meter.warnings()[&id], "blown");
    }

    #[test]
    fn a_supply_is_warned_about_while_it_gives_too_much() {
        let jack = ComponentKind::Connector {
            form: ConnectorForm::UsbPower,
            plug: Plug::Supply {
                volts: 5.0,
                ohms: 0.5,
                rating: 1.0,
            },
        };
        let netlist = NetlistBuilder::new()
            .element("J1", jack, &["a", "0"])
            .build();
        let id = netlist.elements[0].component;
        let mut meter = RatingMeter::new(&netlist);
        for i in 0..100 {
            meter.add(&at(f64::from(i) * 0.001, 4.8));
        }
        assert!(meter.warnings().is_empty());
        for i in 100..200 {
            meter.add(&at(f64::from(i) * 0.001, 3.0));
        }
        assert!(meter.warnings()[&id].ends_with("too much"));
    }
}

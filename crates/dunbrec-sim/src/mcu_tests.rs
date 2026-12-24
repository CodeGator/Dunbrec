//! Microcontroller co-simulation tests: real firmware driving and reading
//! analog circuits.

use dunbrec_core::{ComponentKind as K, ModelLibrary, NetlistBuilder, NodeId, Waveform};
use dunbrec_mcu::asm::{Asm, io, mem};

use crate::mcu::{MCU_R_OUT, MCU_R_PULLUP};
use crate::transient::run;
use crate::{
    Circuit, HaltReason, McuHalt, SimError, Transient, TransientOptions, TransientResult,
    operating_point, transient,
};
use crate::{FileError, FirmwareError, FirmwareFiles, McuIndex, NoFiles};

fn r(ohms: f64) -> K {
    K::Resistor { resistance: ohms }
}
fn c(farads: f64) -> K {
    K::Capacitor {
        capacitance: farads,
        initial_voltage: None,
    }
}
fn dc(v: f64) -> K {
    K::VoltageSource {
        waveform: Waveform::Dc(v),
    }
}
fn mcu(firmware: &str) -> K {
    K::Mcu {
        firmware: firmware.into(),
        clock: 16e6,
        chip: Default::default(),
    }
}

/// A pin driven high into a load is reported only if the load takes more
/// than the pin is meant to give.
#[test]
fn a_pin_that_carries_too_much_is_reported() {
    for (ohms, too_much) in [(100.0, true), (330.0, false)] {
        let mut a = Asm::new();
        a.sbi(io::DDRB, 5);
        a.sbi(io::PORTB, 5);
        a.label("loop");
        a.rjmp("loop");
        let b = NetlistBuilder::new().element("RL", r(ohms), &["D13", "0"]);
        let tag = format!("load{ohms}");
        let circuit = circuit_with_program(b, &a, &tag);
        let mut sim = start(circuit, TransientOptions::new(1e-3).with_max_step(5e-6)).unwrap();
        while sim.step().unwrap().is_some() {}
        let found = sim.pin_overloads();
        if too_much {
            let expected = 5.0 / (ohms + MCU_R_OUT);
            assert_eq!(found.len(), 1, "{found:?}");
            assert_eq!(found[0].0, "U1:D13");
            assert!((found[0].1 - expected).abs() < 1e-3, "{found:?}");
        } else {
            assert!(found.is_empty(), "{found:?}");
        }
    }
}

/// MCU pin nets: "D0".."D13", "A0".."A5".
fn pins() -> Vec<String> {
    dunbrec_mcu::ARDUINO_NAMES
        .iter()
        .map(|s| s.to_string())
        .collect()
}

fn with_mcu(b: NetlistBuilder, firmware: &str) -> NetlistBuilder {
    let names = pins();
    let refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
    b.element("U1", mcu(firmware), &refs)
}

fn circuit(b: NetlistBuilder) -> Circuit {
    Circuit::from_netlist(&b.build(), &ModelLibrary::new()).unwrap()
}

/// The files in a folder, as an application would read them.
struct Folder(std::path::PathBuf);

impl FirmwareFiles for Folder {
    fn read(&self, name: &str, limit: u64) -> Result<String, FileError> {
        dunbrec_core::files::read_text(self.0.join(name), limit).map_err(|e| {
            FileError::Unreadable {
                name: name.to_string(),
                kind: e.kind(),
                why: e.to_string(),
            }
        })
    }
}

/// A simulation that may read the temporary programs.
fn start(circuit: Circuit, options: TransientOptions) -> Result<Transient, SimError> {
    Transient::with_firmware(circuit, options, &Folder(std::env::temp_dir()))
}

/// The temporary program folders a test made, deleted when its thread ends (even if the test
/// fails). Each test runs on a thread of its own.
#[derive(Default)]
struct Programs(std::cell::RefCell<Vec<std::path::PathBuf>>);

impl Drop for Programs {
    fn drop(&mut self) {
        for dir in self.0.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

thread_local! {
    static PROGRAMS: Programs = Programs::default();
}

/// A circuit whose MCU runs an assembled program from a temporary .hex
/// file, to be simulated with [`start`].
fn circuit_with_program(b: NetlistBuilder, program: &Asm, tag: &str) -> Circuit {
    let folder = format!("dunbrec-mcu-{tag}-{}", std::process::id());
    let dir = std::env::temp_dir().join(&folder);
    std::fs::create_dir_all(&dir).unwrap();
    PROGRAMS.with(|p| p.0.borrow_mut().push(dir.clone()));
    let image = program.finish().unwrap();
    std::fs::write(dir.join("fw.hex"), dunbrec_mcu::hex::write(&image)).unwrap();
    circuit(with_mcu(b, &format!("{folder}/fw.hex")))
}

/// [`transient`] with the temporary programs to hand.
fn transient_files(
    circuit: Circuit,
    options: TransientOptions,
) -> Result<TransientResult, SimError> {
    run(start(circuit, options)?)
}

/// Times at which `node` crosses `level` upwards.
fn rising(res: &TransientResult, node: &str, level: f64) -> Vec<f64> {
    let v = res.voltage(node).unwrap();
    (1..v.len())
        .filter(|&i| v[i - 1] < level && v[i] >= level)
        .map(|i| {
            let (t0, t1) = (res.times[i - 1], res.times[i]);
            t0 + (level - v[i - 1]) / (v[i] - v[i - 1]) * (t1 - t0)
        })
        .collect()
}

#[test]
fn blink_drives_a_load_at_the_right_times() {
    // D13 → 1 kΩ → ground: high level 5 V × 1000 / 1025.
    let b = NetlistBuilder::new().element("R1", r(1e3), &["D13", "0"]);
    let res = transient(
        circuit(with_mcu(b, "builtin:blink")),
        TransientOptions::new(1.6),
    )
    .unwrap();
    let ups = rising(&res, "D13", 2.5);
    assert_eq!(ups.len(), 2, "{ups:?}");
    // Timer 1 matches every 31250 × 256 cycles = 0.5 s.
    assert!((ups[0] - 0.5).abs() < 1e-6, "{}", ups[0]);
    assert!((ups[1] - 1.5).abs() < 1e-6, "{}", ups[1]);
    let v_high = res.at(res.voltage("D13").unwrap(), 0.75);
    assert!(
        (v_high - 5.0 * 1e3 / (1e3 + MCU_R_OUT)).abs() < 1e-3,
        "{v_high}"
    );
    let i = res.at(res.current("R1").unwrap(), 0.75);
    assert!((i - v_high / 1e3).abs() < 1e-6);
    assert!(res.at(res.voltage("D13").unwrap(), 1.25).abs() < 1e-3);
}

#[test]
fn pwm_through_an_rc_filter_and_adc_with_serial() {
    // 2.5 V on A0 → ADC 512 → OCR0A = 128 → duty 129/256 on D6, filtered
    // by 10 kΩ / 10 µF (τ = 0.1 s, ripple ≈ 1 mV).
    let b = NetlistBuilder::new()
        .element("V1", dc(2.5), &["A0", "0"])
        .element("R1", r(10e3), &["D6", "f"])
        .element("C1", c(10e-6), &["f", "0"]);
    let res = transient(
        circuit(with_mcu(b, "builtin:pot-pwm-serial")),
        TransientOptions::new(0.8),
    )
    .unwrap();
    let vf = *res.voltage("f").unwrap().last().unwrap();
    let expect = 5.0 * 129.0 / 256.0;
    assert!((vf - expect).abs() < 0.03, "{vf} vs {expect}");
    let text: String = res.serial.iter().map(|b| b.byte as char).collect();
    assert!(
        text.starts_with("Dunbrec AVR demo\r\nA0 = 0512\r\n"),
        "{text:?}"
    );
    assert!(text.matches("A0 = 0512").count() >= 6);
    // Serial timing: 10 bits at 9600 baud apart, back to back.
    let gap = res.serial[1].time - res.serial[0].time;
    assert!((gap - 10.0 * 1664.0 / 16e6).abs() < 1e-7, "{gap}");
}

#[test]
fn adc_follows_a_changing_voltage() {
    // A0 ramps 0 → 5 V over 1 s; the readings printed every 100 ms rise.
    let b = NetlistBuilder::new().element(
        "V1",
        K::VoltageSource {
            waveform: Waveform::Pwl(vec![(0.0, 0.0), (1.0, 5.0)]),
        },
        &["A0", "0"],
    );
    let res = transient(
        circuit(with_mcu(b, "builtin:pot-pwm-serial")),
        TransientOptions::new(1.0).with_max_step(1e-3),
    )
    .unwrap();
    let text: String = res.serial.iter().map(|b| b.byte as char).collect();
    let readings: Vec<u32> = text
        .lines()
        .filter_map(|l| l.trim().strip_prefix("A0 = "))
        .map(|v| v.parse().unwrap())
        .collect();
    assert!(readings.len() >= 8, "{text:?}");
    assert!(readings.windows(2).all(|w| w[1] > w[0]), "{readings:?}");
    // The k-th reading is taken just after k × 100 ms: about k × 102.
    for (k, &v) in readings.iter().enumerate() {
        let expect = (k + 1) as f64 * 0.1 / 1.0 * 1024.0;
        assert!(
            (f64::from(v) - expect).abs() < 6.0,
            "reading {k}: {v} vs {expect}"
        );
    }
}

/// D2 copied to D8 in a tight loop.
fn follower() -> Asm {
    let mut a = Asm::new();
    a.sbi(io::DDRB, 0);
    a.label("loop");
    a.sbic(io::PIND, 2).sbi(io::PORTB, 0);
    a.sbis(io::PIND, 2).cbi(io::PORTB, 0);
    a.rjmp("loop");
    a
}

#[test]
fn inputs_reach_the_firmware_within_a_few_cycles() {
    // A 1 kHz square wave into D2; the firmware copies it to D8.
    let b = NetlistBuilder::new()
        .element(
            "V1",
            K::VoltageSource {
                waveform: Waveform::Pulse {
                    v1: 0.0,
                    v2: 5.0,
                    delay: 0.2e-3,
                    rise: 1e-6,
                    fall: 1e-6,
                    width: 0.5e-3,
                    period: 1e-3,
                },
            },
            &["D2", "0"],
        )
        .element("R1", r(10e3), &["D8", "0"]);
    let res = transient_files(
        circuit_with_program(b, &follower(), "follow"),
        TransientOptions::new(5e-3),
    )
    .unwrap();
    let ins = rising(&res, "D2", 3.0);
    let outs = rising(&res, "D8", 2.5);
    assert_eq!(ins.len(), 5);
    assert_eq!(outs.len(), 5, "{outs:?}");
    for (i, o) in ins.iter().zip(&outs) {
        // Loop of 8 cycles at most, plus the 5 ns output edge.
        let lag = o - i;
        assert!(lag > 0.0 && lag < 0.8e-6, "lag {lag}");
    }
}

#[test]
fn interrupt_driven_response_and_pull_ups() {
    // INT0 on falling edges toggles D9; D4 has its pull-up enabled into
    // 10 kΩ to ground.
    let mut a = Asm::new();
    a.vectors(&[(0, "reset"), (1, "int0")], "reset");
    a.label("reset").init_stack();
    a.sbi(io::DDRB, 1);
    a.sbi(io::PORTD, 4);
    a.ldi(16, 0x02).sts(mem::EICRA, 16);
    a.ldi(16, 0x01).out(io::EIMSK, 16);
    a.ldi(16, 0x01).out(io::SMCR, 16);
    a.sei();
    a.label("idle").sleep().rjmp("idle");
    a.label("int0").sbi(io::PINB, 1).reti();
    let b = NetlistBuilder::new()
        .element(
            "V1",
            K::VoltageSource {
                waveform: Waveform::Pulse {
                    v1: 5.0,
                    v2: 0.0,
                    delay: 1e-3,
                    rise: 1e-6,
                    fall: 1e-6,
                    width: 1e-3,
                    period: 2e-3,
                },
            },
            &["D2", "0"],
        )
        .element("R1", r(10e3), &["D9", "0"])
        .element("R2", r(10e3), &["D4", "0"]);
    let res = transient_files(
        circuit_with_program(b, &a, "int0"),
        TransientOptions::new(6.5e-3),
    )
    .unwrap();
    // Falling edges at 1, 3, 5 ms (crossing 1.5 V a little later).
    let toggles = rising(&res, "D9", 2.5);
    assert_eq!(toggles.len(), 2, "{toggles:?}");
    assert!((toggles[0] - 1e-3).abs() < 2e-6, "{}", toggles[0]);
    assert!((toggles[1] - 5e-3).abs() < 2e-6, "{}", toggles[1]);
    let v4 = *res.voltage("D4").unwrap().last().unwrap();
    let expect = 5.0 * 10e3 / (10e3 + MCU_R_PULLUP);
    assert!((v4 - expect).abs() < 1e-3, "{v4} vs {expect}");
}

#[test]
fn operating_point_sees_floating_pins() {
    let b = NetlistBuilder::new()
        .element("V1", dc(5.0), &["vcc", "0"])
        .element("R1", r(10e3), &["vcc", "D3"]);
    let op = operating_point(&circuit(with_mcu(b, "builtin:blink"))).unwrap();
    assert!((op.voltage_by_name("D3").unwrap() - 5.0).abs() < 1e-3);
}

#[test]
fn firmware_problems_are_reported() {
    let load = || NetlistBuilder::new().element("R1", r(1e3), &["D13", "0"]);
    let err = Transient::new(
        circuit(with_mcu(load(), "nowhere/missing.hex")),
        TransientOptions::new(1e-3),
    )
    .err()
    .unwrap();
    assert!(
        matches!(&err, SimError::Firmware { designator, source: FirmwareError::File(_) }
            if designator == "U1"),
        "{err}"
    );

    // A program that runs into empty flash stops the simulation.
    let mut a = Asm::new();
    a.nop().nop();
    let sim = start(
        circuit_with_program(load(), &a, "crash"),
        TransientOptions::new(1e-3),
    )
    .unwrap();
    let err = run(sim).unwrap_err();
    assert!(err.to_string().contains("empty flash"), "{err}");
}

#[test]
fn live_edits_of_the_mcu_need_a_restart() {
    let netlist = with_mcu(
        NetlistBuilder::new().element("R1", r(1e3), &["D13", "0"]),
        "builtin:blink",
    )
    .build();
    let models = ModelLibrary::new();
    let circuit = Circuit::from_netlist(&netlist, &models).unwrap();
    let mut sim = start(circuit, TransientOptions::free_running(1e-3)).unwrap();
    for _ in 0..50 {
        sim.step().unwrap();
    }
    let u1 = netlist
        .elements
        .iter()
        .position(|e| e.designator == "U1")
        .unwrap();
    assert!(
        sim.update_element(u1, &netlist.elements[u1], &models)
            .unwrap()
    );
    let mut changed = netlist.elements[u1].clone();
    changed.kind = mcu("builtin:fade");
    assert!(!sim.update_element(u1, &changed, &models).unwrap());
    // Ordinary parts still update live alongside an MCU.
    let mut r1 = netlist.elements[0].clone();
    r1.kind = r(2e3);
    assert!(sim.update_element(0, &r1, &models).unwrap());
}

// ---------------------------------------------------------- debugging ---

/// Step the simulation until a microcontroller halts for the debugger.
fn until_halt(sim: &mut Transient) -> (McuHalt, f64) {
    for _ in 0..200_000 {
        sim.step().unwrap().expect("simulation finished");
        if let Some(halt) = sim.take_mcu_halt() {
            return (halt, sim.time());
        }
    }
    panic!("no halt");
}

fn node_index(sim: &Transient, name: &str) -> usize {
    (0..sim.circuit().node_count())
        .find(|&i| sim.circuit().node_name(NodeId(i)) == name)
        .unwrap()
}

/// D13 high for four cycles of an eight-cycle loop.
fn blinker() -> Asm {
    let mut a = Asm::new();
    a.sbi(io::DDRB, 5);
    a.label("loop");
    a.sbi(io::PORTB, 5).nop().nop();
    a.label("late");
    a.cbi(io::PORTB, 5).rjmp("loop");
    a
}

#[test]
fn a_breakpoint_halts_the_whole_simulation_at_its_exact_time() {
    let a = blinker();
    let late = a.label_address("late").unwrap();
    let circuit = circuit_with_program(NetlistBuilder::new(), &a, "bp");
    let mut sim = start(circuit, TransientOptions::free_running(1e-6)).unwrap();
    sim.set_breakpoints(McuIndex(0), &[late]);

    let (halt, t) = until_halt(&mut sim);
    assert_eq!(
        halt,
        McuHalt {
            part: McuIndex(0),
            reason: HaltReason::Breakpoint
        }
    );
    let snap = sim.mcu_snapshot(McuIndex(0)).unwrap();
    assert_eq!(snap.pc, late, "stopped before the breakpoint's instruction");
    // SBI DDRB (2) + SBI PORTB (2) + two NOPs: cycle 6. The simulated time
    // is that cycle, to within half a cycle.
    assert_eq!(snap.cycle, 6);
    assert!((t - 6.0 / 16e6).abs() < 0.5 / 16e6, "t = {t}");
    // The circuit is at the same moment: D13 has been high for two cycles.
    let d13 = node_index(&sim, "D13");
    assert!(sim.sample().voltages[d13] > 4.9);

    // Resuming runs on to the next pass: one loop of 8 cycles later.
    let (halt, t2) = until_halt(&mut sim);
    assert_eq!(halt.reason, HaltReason::Breakpoint);
    assert!((t2 - t - 8.0 / 16e6).abs() < 1e-9, "{}", t2 - t);
    assert_eq!(sim.mcu_snapshot(McuIndex(0)).unwrap().pc, late);
    assert!(sim.sample().voltages[d13] > 4.9);
}

#[test]
fn single_steps_advance_the_chip_and_the_circuit_together() {
    let a = blinker();
    let circuit = circuit_with_program(NetlistBuilder::new(), &a, "step");
    let mut sim = start(circuit, TransientOptions::free_running(1e-6)).unwrap();
    // Cost of each instruction in turn: SBI 2, SBI 2, NOP 1, NOP 1, CBI 2,
    // RJMP 2, then round again: SBI 2, NOP 1.
    let mut cycle = 0u64;
    for (n, cost) in [2u64, 2, 1, 1, 2, 2, 2, 1].into_iter().enumerate() {
        sim.step_mcu(McuIndex(0));
        let (halt, t) = until_halt(&mut sim);
        assert_eq!(halt.reason, HaltReason::Stepped, "step {n}");
        cycle += cost;
        let snap = sim.mcu_snapshot(McuIndex(0)).unwrap();
        assert_eq!(snap.cycle, cycle, "step {n}");
        assert!(
            (t - cycle as f64 / 16e6).abs() < 0.5 / 16e6,
            "step {n}: t = {t}"
        );
    }
}

#[test]
fn an_input_edge_during_a_step_does_not_make_it_run_two_instructions() {
    // Twenty two-cycle instructions (125 ns each) while D2 rises at various
    // moments. Three cases: the edge lands in the first instruction's first
    // half (the step's result is adopted at once), exactly at an instruction
    // boundary (nothing to replay), and in the second half of the second
    // instruction, where the chip must be replayed over the instruction in
    // flight to reach the edge. Every step must still be exactly one
    // instruction.
    for edge in [100e-9, 130e-9, 170e-9] {
        let mut a = Asm::new();
        for _ in 0..20 {
            a.sbiw(24, 1);
        }
        a.label("end").rjmp("end");
        let b = NetlistBuilder::new().element(
            "V1",
            K::VoltageSource {
                waveform: Waveform::Pulse {
                    v1: 0.0,
                    v2: 5.0,
                    delay: edge,
                    rise: 1e-9,
                    fall: 1e-9,
                    width: 1.0,
                    period: 0.0,
                },
            },
            &["D2", "0"],
        );
        let circuit = circuit_with_program(b, &a, "edge");
        let mut sim = start(circuit, TransientOptions::free_running(1e-6)).unwrap();
        for n in 1..=10u64 {
            sim.step_mcu(McuIndex(0));
            let (halt, _) = until_halt(&mut sim);
            assert_eq!(halt.reason, HaltReason::Stepped);
            let snap = sim.mcu_snapshot(McuIndex(0)).unwrap();
            assert_eq!(
                (snap.pc as u64, snap.cycle),
                (n, 2 * n),
                "edge at {edge}, step {n}"
            );
        }
    }
}

/// A circuit whose MCU runs the schematic's own source file `main`.
fn circuit_with_source(
    source: &str,
    language: dunbrec_core::SourceLanguage,
) -> Result<Circuit, SimError> {
    let b = NetlistBuilder::new().element("R1", r(1e3), &["D13", "0"]);
    let mut netlist = with_mcu(b, "source:main").build();
    netlist.sources.insert(
        "main".into(),
        dunbrec_core::SourceFile {
            language,
            text: source.into(),
        },
    );
    Circuit::from_netlist(&netlist, &ModelLibrary::new())
}

#[test]
fn firmware_can_be_assembly_text_stored_with_the_schematic() {
    let circuit = circuit_with_source(
        "
        sbi DDRB, PB5     ; D13 is an output
        sbi PORTB, PB5    ; and high
loop:   rjmp loop
",
        dunbrec_core::SourceLanguage::Asm,
    )
    .unwrap();
    let res = transient(circuit, TransientOptions::new(1e-3)).unwrap();
    let v = res.at(res.voltage("D13").unwrap(), 0.5e-3);
    assert!((v - 5.0 * 1e3 / (1e3 + MCU_R_OUT)).abs() < 1e-3, "{v}");
}

#[test]
fn a_source_file_with_errors_reports_them_by_line() {
    let circuit = circuit_with_source(
        "nop\nldi r16, nothing\n\nbogus r1\n",
        dunbrec_core::SourceLanguage::Asm,
    )
    .unwrap();
    let err = transient(circuit, TransientOptions::new(1e-3)).unwrap_err();
    let text = err.to_string();
    assert!(text.contains("U1"), "{text}");
    assert!(
        text.contains("main:2:10: 'nothing' is not defined"),
        "{text}"
    );
    assert!(text.contains("main:4:1:"), "{text}");
}

#[test]
fn a_missing_source_file_or_a_cpp_sketch_is_explained() {
    let b = NetlistBuilder::new().element("R1", r(1e3), &["D13", "0"]);
    let netlist = with_mcu(b, "source:gone").build();
    let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
    let err = transient(circuit, TransientOptions::new(1e-3)).unwrap_err();
    assert!(
        err.to_string().contains("no source file called 'gone'"),
        "{err}"
    );

    let circuit =
        circuit_with_source("void setup() {}", dunbrec_core::SourceLanguage::Cpp).unwrap();
    let err = transient(circuit, TransientOptions::new(1e-3)).unwrap_err();
    assert!(err.to_string().contains("C++ sketch"), "{err}");
}

#[test]
fn an_arduino_sketch_built_by_the_real_toolchain_blinks_the_led_in_the_circuit() {
    let Some(cli) = dunbrec_mcu::arduino::find_cli() else {
        eprintln!("arduino-cli not installed: skipped");
        return;
    };
    let sketch = "void setup() { pinMode(LED_BUILTIN, OUTPUT); }\n\
                  void loop() { digitalWrite(LED_BUILTIN, HIGH); delay(250); \
                  digitalWrite(LED_BUILTIN, LOW); delay(250); }\n";
    // Not built yet: the circuit says so.
    let circuit = circuit_with_source(sketch, dunbrec_core::SourceLanguage::Cpp).unwrap();
    let err = transient(circuit, TransientOptions::new(1e-3)).unwrap_err();
    assert!(err.to_string().contains("press Build"), "{err}");
    // Build it, and the same circuit runs the compiled program.
    let built = dunbrec_mcu::arduino::build(&cli, dunbrec_core::Chip::Atmega328p, "blink", sketch)
        .expect("builds");
    dunbrec_mcu::arduino::remember(dunbrec_core::Chip::Atmega328p, sketch, built.image);
    let circuit = circuit_with_source(sketch, dunbrec_core::SourceLanguage::Cpp).unwrap();
    let res = transient(circuit, TransientOptions::new(1.1)).unwrap();
    let ups = rising(&res, "D13", 2.5);
    // delay(250) high, delay(250) low: a rising edge every half second.
    assert!(ups.len() >= 2, "{ups:?}");
    let period = ups[1] - ups[0];
    assert!((period - 0.5).abs() < 0.02, "period {period}");
}

#[test]
fn a_sketch_built_for_the_atmega168_runs_on_it() {
    use dunbrec_core::Chip;
    let Some(cli) = dunbrec_mcu::arduino::find_cli() else {
        eprintln!("arduino-cli not installed: skipped");
        return;
    };
    // millis, Serial and analogWrite, from the other chip's board.
    let sketch = "void setup() { Serial.begin(9600); analogWrite(6, 64); }\n\
                  void loop() { delay(20); Serial.println(RAMEND); }\n";
    let built = dunbrec_mcu::arduino::build(&cli, Chip::Atmega168, "small", sketch)
        .unwrap_or_else(|e| panic!("the sketch should build:\n{e:?}"));
    dunbrec_mcu::arduino::remember(Chip::Atmega168, sketch, built.image);
    // Built for one chip is not built for the other.
    assert!(dunbrec_mcu::arduino::cached_image(Chip::Atmega328p, sketch).is_none());
    let mut netlist = with_mcu(NetlistBuilder::new(), "source:main").build();
    for e in &mut netlist.elements {
        if let K::Mcu { chip, .. } = &mut e.kind {
            *chip = Chip::Atmega168;
        }
    }
    netlist.sources.insert(
        "main".into(),
        dunbrec_core::SourceFile {
            language: dunbrec_core::SourceLanguage::Cpp,
            text: sketch.into(),
        },
    );
    let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
    let res = transient(circuit, TransientOptions::new(0.1)).unwrap();
    // 0x4FF, the end of its RAM.
    assert!(
        serial_text(&res).starts_with("1279\r\n1279"),
        "{:?}",
        serial_text(&res)
    );
    let ups = rising(&res, "D6", 2.5);
    assert!(ups.len() > 50, "{}", ups.len());
}

// ---- Real Arduino sketches, compiled by the real toolchain ---------------
//
// These are the most valuable checks of the emulator: firmware not written
// by us, built by avr-gcc against the real Arduino core. Each does nothing
// on a machine without arduino-cli.

/// Build `sketch` with the real toolchain and remember the image, so a
/// circuit can run it as source file `main`. False if there is no tool.
fn build_real_sketch(sketch: &str) -> bool {
    let Some(cli) = dunbrec_mcu::arduino::find_cli() else {
        eprintln!("arduino-cli not installed: skipped");
        return false;
    };
    let built = dunbrec_mcu::arduino::build(&cli, dunbrec_core::Chip::Atmega328p, "main", sketch)
        .unwrap_or_else(|e| panic!("the sketch should build:\n{e:?}"));
    dunbrec_mcu::arduino::remember(dunbrec_core::Chip::Atmega328p, sketch, built.image);
    true
}

/// A circuit with the chip running sketch `main` plus whatever `wire` adds.
fn sketch_circuit(sketch: &str, wire: impl FnOnce(NetlistBuilder) -> NetlistBuilder) -> Circuit {
    let mut netlist = with_mcu(wire(NetlistBuilder::new()), "source:main").build();
    netlist.sources.insert(
        "main".into(),
        dunbrec_core::SourceFile {
            language: dunbrec_core::SourceLanguage::Cpp,
            text: sketch.into(),
        },
    );
    Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap()
}

fn serial_text(res: &TransientResult) -> String {
    res.serial.iter().map(|b| b.byte as char).collect()
}

#[test]
fn sketch_analog_write_gives_the_right_duty_cycle() {
    let sketch = "void setup() { pinMode(6, OUTPUT); analogWrite(6, 64); }\nvoid loop() {}\n";
    if !build_real_sketch(sketch) {
        return;
    }
    // D6 through 10 kΩ / 10 µF (τ = 0.1 s): the average of the PWM.
    let circuit = sketch_circuit(sketch, |b| {
        b.element("R1", r(10e3), &["D6", "f"])
            .element("C1", c(10e-6), &["f", "0"])
    });
    let res = transient(circuit, TransientOptions::new(0.8)).unwrap();
    let v = *res.voltage("f").unwrap().last().unwrap();
    // Fast PWM: (64 + 1) / 256 of 5 V.
    let expect = 5.0 * 65.0 / 256.0;
    assert!((v - expect).abs() < 0.05, "{v} vs {expect}");
}

#[test]
fn sketch_analog_read_and_serial_print() {
    let sketch = "void setup() { Serial.begin(9600); }\n\
                  void loop() { Serial.println(analogRead(A0)); delay(100); }\n";
    if !build_real_sketch(sketch) {
        return;
    }
    let circuit = sketch_circuit(sketch, |b| b.element("V1", dc(2.5), &["A0", "0"]));
    let res = transient(circuit, TransientOptions::new(0.55)).unwrap();
    let text = serial_text(&res);
    let readings: Vec<i32> = text.lines().filter_map(|l| l.trim().parse().ok()).collect();
    assert!(readings.len() >= 4, "{text:?}");
    // 2.5 V of 5 V on a 10-bit converter: 511 or 512.
    for v in &readings {
        assert!((510..=513).contains(v), "{readings:?}");
    }
    assert!(text.ends_with("\r\n") || text.contains("\r\n"), "{text:?}");
}

#[test]
fn sketch_millis_counts_real_milliseconds() {
    let sketch = "void setup() { Serial.begin(9600); }\n\
                  void loop() { Serial.println(millis()); delay(100); }\n";
    if !build_real_sketch(sketch) {
        return;
    }
    let circuit = sketch_circuit(sketch, |b| b.element("R1", r(1e3), &["D13", "0"]));
    let res = transient(circuit, TransientOptions::new(0.65)).unwrap();
    let text = serial_text(&res);
    let times: Vec<i64> = text.lines().filter_map(|l| l.trim().parse().ok()).collect();
    assert!(times.len() >= 5, "{text:?}");
    // Arduino's millis() ticks in 1.024 ms steps and corrects them, so a
    // reading may be a millisecond off, but the loops stay 100 ms apart on
    // average (the print is buffered and costs no time).
    for pair in times.windows(2) {
        let gap = pair[1] - pair[0];
        assert!((99..=101).contains(&gap), "{times:?}");
    }
    let span = times[times.len() - 1] - times[0];
    let expect = 100 * (times.len() as i64 - 1);
    assert!((span - expect).abs() <= 1, "{times:?}");
}

/// A 0 V to 5 V pulse train with fast edges.
fn pulse(width: f64, period: f64) -> K {
    K::VoltageSource {
        waveform: Waveform::Pulse {
            v1: 0.0,
            v2: 5.0,
            delay: 0.0,
            rise: 1e-6,
            fall: 1e-6,
            width,
            period,
        },
    }
}

/// Times at which `node` crosses `level` downwards.
fn falling(res: &TransientResult, node: &str, level: f64) -> Vec<f64> {
    let v = res.voltage(node).unwrap();
    (1..v.len())
        .filter(|&i| v[i - 1] >= level && v[i] < level)
        .map(|i| {
            let (t0, t1) = (res.times[i - 1], res.times[i]);
            t0 + (level - v[i - 1]) / (v[i] - v[i - 1]) * (t1 - t0)
        })
        .collect()
}

/// The numbers on each line of the serial output that has `count` of them.
fn serial_rows(res: &TransientResult, count: usize) -> Vec<Vec<f64>> {
    serial_text(res)
        .lines()
        .filter_map(|l| {
            let row: Vec<f64> = l
                .split_whitespace()
                .filter_map(|w| w.parse().ok())
                .collect();
            (row.len() == count).then_some(row)
        })
        .collect()
}

/// `attachInterrupt` on `pin` (external interrupt 0 is D2, 1 is D3) counts
/// the edges of a 1 kHz signal: each 100 ms of the loop adds 100 rising
/// edges, or 100 falling ones, or 200 of either.
fn edges_counted(pin: u8, mode: &str) -> Vec<f64> {
    let sketch = format!(
        "volatile unsigned int n;\n\
         void isr() {{ n++; }}\n\
         void setup() {{ Serial.begin(9600); pinMode({pin}, INPUT);\n\
           attachInterrupt(digitalPinToInterrupt({pin}), isr, {mode}); }}\n\
         void loop() {{ noInterrupts(); unsigned int c = n; interrupts();\n\
           Serial.println(c); delay(100); }}\n"
    );
    if !build_real_sketch(&sketch) {
        return Vec::new();
    }
    let net = format!("D{pin}");
    let circuit = sketch_circuit(&sketch, |b| {
        b.element("V1", pulse(0.5e-3, 1e-3), &[&net, "0"])
    });
    let res = transient(circuit, TransientOptions::new(0.65)).unwrap();
    let counts: Vec<f64> = serial_rows(&res, 1).into_iter().map(|r| r[0]).collect();
    assert!(counts.len() >= 5, "{:?}", serial_text(&res));
    counts.windows(2).map(|w| w[1] - w[0]).collect()
}

#[test]
fn sketch_attach_interrupt_counts_edges_on_both_pins() {
    for (pin, mode, expect) in [
        (2, "RISING", 100.0),
        (2, "FALLING", 100.0),
        (2, "CHANGE", 200.0),
        (3, "RISING", 100.0),
    ] {
        let steps = edges_counted(pin, mode);
        for step in &steps {
            assert!(
                (step - expect).abs() <= 3.0,
                "D{pin} {mode}: expected {expect} a step, got {steps:?}"
            );
        }
    }
}

/// The numbers on each line of the serial output that has `count` of them,
/// each with the time (s) the sketch printed it, found from the end of the
/// first character's stop bit at 9600 baud.
fn timed_serial_rows(res: &TransientResult, count: usize) -> Vec<(f64, Vec<f64>)> {
    let mut rows = Vec::new();
    let (mut text, mut first) = (String::new(), None);
    for b in &res.serial {
        first.get_or_insert(b.time - 10.0 / 9600.0);
        if b.byte == b'\n' {
            let row: Vec<f64> = text
                .split_whitespace()
                .filter_map(|w| w.parse().ok())
                .collect();
            if row.len() == count {
                rows.push((first.unwrap(), row));
            }
            (text, first) = (String::new(), None);
        } else {
            text.push(b.byte as char);
        }
    }
    rows
}

#[test]
fn sketch_timer1_compare_and_overflow_interrupts_run_at_the_right_rate() {
    // Compare match every 2000 counts of a 2 MHz clock: once a millisecond.
    // (The Arduino start-up code leaves flags set that would fire an
    // interrupt at once, so a careful sketch clears them: `TIFR1 = 0xFF`.)
    let compare = "volatile unsigned long ms;
        ISR(TIMER1_COMPA_vect) { ms++; }
        void setup() { Serial.begin(9600); cli(); TCCR1A = 0;
          TCCR1B = (1 << WGM12) | (1 << CS11); OCR1A = 1999; TCNT1 = 0;
          TIFR1 = 0xFF; TIMSK1 = (1 << OCIE1A); sei(); }
        void loop() { noInterrupts(); unsigned long c = ms; interrupts();
          Serial.println(c); delay(100); }
";
    // Overflow of the 16-bit counter every 65536 counts of a 2 MHz clock.
    let overflow = "volatile unsigned long n;
        ISR(TIMER1_OVF_vect) { n++; }
        void setup() { Serial.begin(9600); cli(); TCCR1A = 0; TCCR1B = (1 << CS11);
          TCNT1 = 0; TIFR1 = 0xFF; TIMSK1 = (1 << TOIE1); sei(); }
        void loop() { noInterrupts(); unsigned long c = n; interrupts();
          Serial.println(c); delay(100); }
";
    // With ICR1 as TOP, reaching it raises the capture interrupt.
    let top = "volatile unsigned long ms;
        ISR(TIMER1_CAPT_vect) { ms++; }
        void setup() { Serial.begin(9600); cli(); TCCR1A = 0;
          TCCR1B = (1 << WGM13) | (1 << WGM12) | (1 << CS11); ICR1 = 1999; TCNT1 = 0;
          TIFR1 = 0xFF; TIMSK1 = (1 << ICIE1); sei(); }
        void loop() { noInterrupts(); unsigned long c = ms; interrupts();
          Serial.println(c); delay(100); }
";
    for (sketch, per_count) in [(compare, 1e-3), (overflow, 65536.0 / 2e6), (top, 1e-3)] {
        if !build_real_sketch(sketch) {
            return;
        }
        let circuit = sketch_circuit(sketch, |b| b.element("R1", r(1e3), &["D13", "0"]));
        let res = transient(circuit, TransientOptions::new(0.65)).unwrap();
        let rows = timed_serial_rows(&res, 1);
        assert!(rows.len() >= 5, "{:?}", serial_text(&res));
        for (time, row) in &rows {
            // Counting from a moment after reset, and a whole count at a time.
            let expect = time / per_count;
            assert!(
                (row[0] - expect).abs() <= 1.5,
                "{row:?} at {time} s: expected {expect}; all {rows:?}"
            );
        }
    }
}

#[test]
fn sketch_tone_makes_the_requested_frequency_and_stops_after_its_duration() {
    // 1 kHz for 50 ms, then silence.
    let sketch = "void setup() { tone(8, 1000, 50); }\nvoid loop() {}\n";
    if !build_real_sketch(sketch) {
        return;
    }
    let circuit = sketch_circuit(sketch, |b| b.element("R1", r(1e3), &["D8", "0"]));
    let res = transient(circuit, TransientOptions::new(0.2)).unwrap();
    let edges = rising(&res, "D8", 2.5);
    assert!(
        (48..=52).contains(&edges.len()),
        "{} rising edges in 50 ms of 1 kHz",
        edges.len()
    );
    let period = (edges[edges.len() - 1] - edges[0]) / (edges.len() as f64 - 1.0);
    assert!((period - 1e-3).abs() < 2e-5, "period {period}");
    assert!(*edges.last().unwrap() < 0.06, "{edges:?}");
}

#[test]
fn sketch_pulse_in_measures_pulse_widths_in_microseconds() {
    let sketch = "void setup() { Serial.begin(9600); pinMode(2, INPUT); }\n\
        void loop() { unsigned long h = pulseIn(2, HIGH); unsigned long l = pulseIn(2, LOW);\n\
          Serial.print(h); Serial.print(' '); Serial.println(l); delay(100); }\n";
    if !build_real_sketch(sketch) {
        return;
    }
    // High for 1.5 ms of every 5 ms.
    let circuit = sketch_circuit(sketch, |b| {
        b.element("V1", pulse(1.5e-3, 5e-3), &["D2", "0"])
    });
    let res = transient(circuit, TransientOptions::new(0.65)).unwrap();
    let rows = serial_rows(&res, 2);
    assert!(rows.len() >= 4, "{:?}", serial_text(&res));
    for row in &rows {
        assert!((row[0] - 1500.0).abs() <= 30.0, "high: {row:?}");
        assert!((row[1] - 3500.0).abs() <= 70.0, "low: {row:?}");
    }
}

#[test]
fn sketch_shift_out_sends_bits_in_the_requested_order() {
    // 0xA5 most significant bit first, then 0x01 least significant bit first.
    let sketch = "void setup() { pinMode(11, OUTPUT); pinMode(12, OUTPUT);\n\
          shiftOut(12, 11, MSBFIRST, 0xA5); shiftOut(12, 11, LSBFIRST, 0x01); }\n\
        void loop() {}\n";
    if !build_real_sketch(sketch) {
        return;
    }
    let circuit = sketch_circuit(sketch, |b| {
        b.element("R1", r(1e3), &["D11", "0"])
            .element("R2", r(1e3), &["D12", "0"])
    });
    let res = transient(circuit, TransientOptions::new(0.01)).unwrap();
    let (up, down) = (rising(&res, "D11", 2.5), falling(&res, "D11", 2.5));
    assert_eq!(up.len(), 16, "clock pulses");
    // The data pin in the middle of each clock pulse.
    let data = res.voltage("D12").unwrap();
    let bits: Vec<u8> = up
        .iter()
        .zip(&down)
        .map(|(&t0, &t1)| u8::from(res.at(data, 0.5 * (t0 + t1)) > 2.5))
        .collect();
    assert_eq!(bits, [1, 0, 1, 0, 0, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn sketch_pin_change_interrupts_work_on_all_three_ports() {
    // One pin of each group, each fed its own frequency.
    let sketch = "volatile unsigned int b, c, d;
        ISR(PCINT0_vect) { b++; }
        ISR(PCINT1_vect) { c++; }
        ISR(PCINT2_vect) { d++; }
        void setup() { Serial.begin(9600);
          PCMSK0 = (1 << PCINT0); PCMSK1 = (1 << PCINT8); PCMSK2 = (1 << PCINT20);
          PCIFR = 7; PCICR = 7; }
        void loop() { noInterrupts(); unsigned int x = b, y = c, z = d; interrupts();
          Serial.print(x); Serial.print(' '); Serial.print(y); Serial.print(' ');
          Serial.println(z); delay(100); }
";
    if !build_real_sketch(sketch) {
        return;
    }
    let circuit = sketch_circuit(sketch, |n| {
        n.element("V1", pulse(0.5e-3, 1e-3), &["D8", "0"])
            .element("V2", pulse(1e-3, 2e-3), &["A0", "0"])
            .element("V3", pulse(2e-3, 4e-3), &["D4", "0"])
    });
    let res = transient(circuit, TransientOptions::new(0.65)).unwrap();
    let rows = serial_rows(&res, 3);
    assert!(rows.len() >= 5, "{:?}", serial_text(&res));
    // Both edges of 1 kHz, 500 Hz and 250 Hz, in each 100 ms.
    for pair in rows.windows(2) {
        for (port, expect) in [200.0, 100.0, 50.0].into_iter().enumerate() {
            let step = pair[1][port] - pair[0][port];
            assert!((step - expect).abs() <= 3.0, "port {port}: {rows:?}");
        }
    }
}

#[test]
fn sketch_analog_write_on_the_pins_of_timers_1_and_2() {
    for pins in [["D9", "D10"], ["D11", "D3"]] {
        let [first, second] = [&pins[0][1..], &pins[1][1..]];
        let sketch = format!(
            "void setup() {{ analogWrite({first}, 64); analogWrite({second}, 191); }}\n\
             void loop() {{}}\n"
        );
        if !build_real_sketch(&sketch) {
            return;
        }
        let circuit = sketch_circuit(&sketch, |b| {
            b.element("R1", r(10e3), &[pins[0], "f"])
                .element("C1", c(10e-6), &["f", "0"])
                .element("R2", r(10e3), &[pins[1], "g"])
                .element("C2", c(10e-6), &["g", "0"])
        });
        let res = transient(circuit, TransientOptions::new(0.8)).unwrap();
        // These timers are phase correct, unlike timer 0: the duty is
        // value / 255, and the period 510 counts of 16 MHz / 64.
        for (node, pin, value) in [("f", pins[0], 64.0), ("g", pins[1], 191.0)] {
            let v = *res.voltage(node).unwrap().last().unwrap();
            let expect = 5.0 * value / 255.0;
            assert!((v - expect).abs() < 0.05, "{pin}: {v} vs {expect}");
            let edges = rising(&res, pin, 2.5);
            let period = (edges[edges.len() - 1] - edges[0]) / (edges.len() as f64 - 1.0);
            assert!(
                (period - 510.0 * 64.0 / 16e6).abs() < 2e-5,
                "{pin}: {period}"
            );
        }
    }
}

#[test]
fn sketch_timer1_input_capture_measures_pulse_widths() {
    // Counting at 2 MHz, taking each edge of D8 in turn.
    let sketch = "volatile unsigned int rose, high, low;
        ISR(TIMER1_CAPT_vect) {
          unsigned int t = ICR1;
          if (TCCR1B & (1 << ICES1)) { low = t - rose; rose = t; }
          else { high = t - rose; rose = t; }
          TCCR1B ^= (1 << ICES1); TIFR1 = (1 << ICF1); }
        void setup() { Serial.begin(9600); pinMode(8, INPUT); cli(); TCCR1A = 0;
          TCCR1B = (1 << ICES1) | (1 << CS11); TIFR1 = 0xFF; TIMSK1 = (1 << ICIE1);
          sei(); }
        void loop() { delay(100); noInterrupts(); unsigned int h = high, l = low;
          interrupts(); Serial.print(h / 2); Serial.print(' '); Serial.println(l / 2); }
";
    if !build_real_sketch(sketch) {
        return;
    }
    // High for 1.5 ms of every 5 ms.
    let circuit = sketch_circuit(sketch, |b| {
        b.element("V1", pulse(1.5e-3, 5e-3), &["D8", "0"])
    });
    let res = transient(circuit, TransientOptions::new(0.65)).unwrap();
    let rows = serial_rows(&res, 2);
    assert!(rows.len() >= 4, "{:?}", serial_text(&res));
    for row in &rows {
        assert!((row[0] - 1500.0).abs() <= 5.0, "high: {row:?}");
        assert!((row[1] - 3500.0).abs() <= 5.0, "low: {row:?}");
    }
}

const BLINK_SOURCE: &str = "sbi DDRB, PB5\nloop: rjmp loop\n";

#[test]
fn a_source_file_is_named_by_its_path() {
    let expected = dunbrec_mcu::asm_text::assemble(BLINK_SOURCE).unwrap().image;
    // Open in the schematic under its path: built from that text, even
    // though no such file exists.
    let mut sources = std::collections::BTreeMap::new();
    sources.insert(
        "fw/main.asm".to_string(),
        dunbrec_core::SourceFile {
            language: dunbrec_core::SourceLanguage::Asm,
            text: BLINK_SOURCE.into(),
        },
    );
    let image = crate::load_firmware(
        dunbrec_core::Chip::Atmega328p,
        "fw/main.asm",
        &NoFiles,
        &sources,
    )
    .unwrap();
    assert_eq!(image, expected);

    // Not open: read from disk, relative to the schematic's folder.
    let dir = std::env::temp_dir().join(format!("dunbrec-src-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("fw")).unwrap();
    std::fs::write(dir.join("fw").join("main.asm"), BLINK_SOURCE).unwrap();
    let none = std::collections::BTreeMap::new();
    let image = crate::load_firmware(
        dunbrec_core::Chip::Atmega328p,
        " fw/main.asm ",
        &Folder(dir.clone()),
        &none,
    )
    .unwrap();
    assert_eq!(image, expected);

    // The text open in the schematic wins over the file on disk.
    let mut edited = sources.clone();
    edited.get_mut("fw/main.asm").unwrap().text = "nop\nloop: rjmp loop\n".into();
    let image = crate::load_firmware(
        dunbrec_core::Chip::Atmega328p,
        "fw/main.asm",
        &Folder(dir.clone()),
        &edited,
    )
    .unwrap();
    assert_ne!(image, expected);

    // Errors name the file.
    std::fs::write(dir.join("bad.asm"), "bogus r1\n").unwrap();
    let err = crate::load_firmware(
        dunbrec_core::Chip::Atmega328p,
        "bad.asm",
        &Folder(dir.clone()),
        &none,
    )
    .unwrap_err();
    assert!(
        matches!(&err, FirmwareError::Assembly { name, .. } if name == "bad.asm"),
        "{err}"
    );
    assert!(err.to_string().starts_with("bad.asm:1:1:"), "{err}");
    // A missing file is explained, and a hex path still works as before.
    let err = crate::load_firmware(
        dunbrec_core::Chip::Atmega328p,
        "gone.asm",
        &Folder(dir.clone()),
        &none,
    )
    .unwrap_err();
    assert!(
        matches!(
            &err,
            FirmwareError::File(FileError::Unreadable {
                kind: std::io::ErrorKind::NotFound,
                ..
            })
        ),
        "{err}"
    );
    let err = crate::load_firmware(
        dunbrec_core::Chip::Atmega328p,
        "gone.hex",
        &Folder(dir.clone()),
        &none,
    )
    .unwrap_err();
    assert!(
        matches!(
            &err,
            FirmwareError::File(FileError::Unreadable {
                kind: std::io::ErrorKind::NotFound,
                ..
            })
        ),
        "{err}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn source_files_are_recognised_by_their_extension() {
    use dunbrec_core::{SourceLanguage::*, source_language_of};
    assert_eq!(source_language_of("main.asm"), Some(Asm));
    assert_eq!(source_language_of("fw/Blink.S"), Some(Asm));
    assert_eq!(source_language_of("sketch.ino"), Some(Cpp));
    assert_eq!(source_language_of("a.CPP"), Some(Cpp));
    assert_eq!(source_language_of("main"), None);
    assert_eq!(source_language_of("blink.hex"), None);
    assert_eq!(source_language_of("builtin:blink"), None);
}

#[test]
fn a_sketch_is_unbuilt_until_the_text_it_has_now_is_built() {
    use dunbrec_core::{SourceFile, SourceLanguage};
    let text = "void setup() {} void loop() {} // never built by another test";
    let file = |language, text: &str| SourceFile {
        language,
        text: text.into(),
    };
    let sources = std::collections::BTreeMap::from([
        ("a.ino".to_string(), file(SourceLanguage::Cpp, text)),
        ("b.asm".to_string(), file(SourceLanguage::Asm, "nop")),
        ("kept".to_string(), file(SourceLanguage::Cpp, text)),
    ]);
    let unbuilt = |reference: &str| {
        crate::unbuilt_sketch(
            dunbrec_core::Chip::Atmega328p,
            reference,
            &NoFiles,
            &sources,
        )
    };
    assert_eq!(unbuilt(" a.ino "), Some(("a.ino".into(), text.into())));
    assert_eq!(unbuilt("source:kept"), Some(("kept".into(), text.into())));
    // Nothing to build: assembly, a built-in, a .hex file, a missing file.
    for other in [
        "b.asm",
        "builtin:blink",
        "fw.hex",
        "missing.ino",
        "source:no",
        "",
    ] {
        assert_eq!(unbuilt(other), None, "{other}");
    }
    // A sketch that is not open is read from disk.
    let dir = std::env::temp_dir().join(format!("dunbrec-unbuilt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("disk.ino"), text).unwrap();
    assert!(
        crate::unbuilt_sketch(
            dunbrec_core::Chip::Atmega328p,
            "disk.ino",
            &Folder(dir.clone()),
            &sources
        )
        .is_some()
    );
    dunbrec_mcu::arduino::remember(dunbrec_core::Chip::Atmega328p, text, vec![0, 0]);
    assert_eq!(unbuilt("a.ino"), None, "built");
    assert!(
        crate::unbuilt_sketch(
            dunbrec_core::Chip::Atmega328p,
            "disk.ino",
            &Folder(dir.clone()),
            &sources
        )
        .is_none()
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn sketch_drives_a_74hc595_and_a_max7219_with_shift_out() {
    // The 595 on D12 (data), D11 (shift) and D10 (latch); the MAX7219 on D9
    // (data), D8 (clock) and D7 (load), told to show a 4 on one digit.
    let sketch = "void send(byte reg, byte value) { digitalWrite(7, LOW);
          shiftOut(9, 8, MSBFIRST, reg); shiftOut(9, 8, MSBFIRST, value);
          digitalWrite(7, HIGH); }
        void setup() { for (int pin = 7; pin <= 12; pin++) pinMode(pin, OUTPUT);
          digitalWrite(10, LOW); shiftOut(12, 11, MSBFIRST, 0xC5); digitalWrite(10, HIGH);
          send(0x0C, 1); send(0x0B, 0); send(0x0A, 15); send(0x09, 1); send(0x01, 4); }
        void loop() {}\n";
    if !build_real_sketch(sketch) {
        return;
    }
    let segments = ["a", "b", "c", "d", "e", "f", "g", "dp"];
    let outputs = ["qa", "qb", "qc", "qd", "qe", "qf", "qg", "qh"];
    let circuit = sketch_circuit(sketch, |b| {
        let mut shift = vec!["D12", "D10", "D11", "vcc", "0"];
        shift.extend(outputs);
        shift.push("next");
        let mut driver = vec!["D9", "D7", "D8", "dout"];
        driver.extend(["d0", "d1", "d2", "d3", "d4", "d5", "d6", "d7"]);
        driver.extend(segments);
        let kind = K::Max7219 {
            segment_current: 0.040,
        };
        let mut b = b
            .element(
                "VCC",
                K::VoltageSource {
                    waveform: Waveform::Dc(5.0),
                },
                &["vcc", "0"],
            )
            .element("U2", K::Hc595, &shift)
            .element("U3", kind, &driver);
        for (i, net) in outputs.iter().chain(&segments).enumerate() {
            b = b.element(&format!("R{i}"), r(100.0), &[net, "0"]);
        }
        b
    });
    let res = transient(circuit, TransientOptions::new(0.01)).unwrap();
    let digit = res.voltage("d0").unwrap();
    // A time at which the only digit is lit, once all is sent.
    let lit = (0..res.times.len())
        .rev()
        .find(|&i| digit[i] < 1.0)
        .expect("the digit is lit");
    let on = |nets: &[&str], i: usize| -> Vec<bool> {
        nets.iter()
            .map(|n| res.voltage(n).unwrap()[i] > 3.0)
            .collect()
    };
    // A 4 is segments b, c, f and g.
    assert_eq!(
        on(&segments, lit),
        [false, true, true, false, false, true, true, false]
    );
    // 0xC5 with QA holding the last bit sent.
    assert_eq!(
        on(&outputs, res.times.len() - 1),
        [true, false, true, false, false, false, true, true]
    );
}

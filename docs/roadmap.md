# Roadmap

**The one place for features and future work.** If it is something Dunbrec could have, it is here
and nowhere else. Other documents describe how things work or why they
were built that way; they hold no plans. Being listed here does not mean a thing is agreed or
planned: ask first (see HANDOFF.md). When something is built, take it off this list; what is left
of it stays as its own item.

Suggested first two: the rest of the "why isn't this working?" checks, and the rest of the parameter sweeps.

## Layout and editing

_Nothing open._

## Simulation

- [ ] Parameter sweeps: overlaid traces, and the same for AC and transient.
- [ ] Circuit temperature: SPICE import and export (`.TEMP`).
- [ ] Temperature sweeps: resistor temperature coefficients.
- [ ] Monte Carlo and tolerance runs: the spread of results from component tolerances.
- [ ] Scope cursors and automatic measurements: rise time, RMS, frequency, THD.
- [ ] Operating-point overlay: current arrows and power on the schematic, hot parts glowing.
- [ ] Run until a condition: pause when a node crosses a threshold.
- [ ] Worst-case analysis: every tolerance at its extreme at once; cheaper than Monte Carlo.
- [ ] Power budget: a table of each part's dissipation, supply current and efficiency, with parts
  over their rating flagged (`ratings.rs` has much of it).
- [ ] Stability margin: gain and phase margin from an AC sweep, for op-amp circuits.
- [ ] Thermal estimate: temperature rise from a part's power and its thermal resistance.
- [ ] Battery life: the average current over a run gives hours for a chosen cell.
- [ ] Bode plot button: sweep an input and plot gain and phase without setting up an AC analysis.
- [ ] Curve tracer: I-V curves for a diode or transistor on its own, which also checks the part
  models against their data sheets.

## Learning and debugging

- [x] "Why isn't this working?" checks (Checks panel, `Netlist::behaviour_checks`): a shorted voltage
  source, an LED straight across a supply, an LED with no resistor, logic inputs nothing drives. Not yet seen in the app.
  - [ ] More checks: a supply shorted through wires only, a net with no DC path to ground, a chip
    without power, fixes that can be applied with a click.
- [ ] Guided lessons with a goal and automatic checking, built on the tour and examples.
  - [ ] Learning paths: an ordered course (Ohm's law, dividers, RC, diodes, transistors, op-amps,
    digital) linking the lessons, quizzes, calculators and examples, with a tick on each finished
    step. Needs the least new machinery (suggested first).
  - [ ] Build to a target: "make this LED draw about 10 mA", checked against the simulator, with
    more than one right answer.
- [x] Calculators for common circuit equations, in a tab beside the circuits, a list on the left (Learn >
  Calculators, `calculators.rs`; the sums are in `dunbrec_core::calc`), each with a teaching lesson
  (`lessons.rs`): Ohm's law and power, voltage divider, LED resistor, RC and RL, resistor color code
  (three, four or five bands, both ways), capacitor code, series and parallel. Not yet seen by the user
  at its final size.
  - [ ] More calculators: 555 timer, filter design, op-amp gain, regulator heat, reactance and
    resonance, six-band (temperature coefficient) resistors; a chart of what each color means, as a popup if wanted.
  - [ ] "Place in circuit": put the calculated parts into the drawing with their values set. How it
    would work is not worked out yet.
- [x] Quizzes (Learn > Quizzes, `quiz.rs`, `quiz/`): a tab with the question at the left and a circuit to
  probe beside it. Questions are made from templates with random part values, so they don't repeat,
  and a circuit's answer is checked against the simulator, never a stored table. Fourteen kinds: Ohm's
  law, power, resistor bands and capacitor code (read off a picture), divider, loaded divider, series
  and parallel, current in a branch, LED current, diode drop, transistor bias, transistor switch,
  inverting and non-inverting op-amp. Each has a theory popup, three hints, and counts towards a
  streak and a progress gauge kept in the settings (kinds that go badly come up more often). Not yet seen by the user in its final form.
  - [ ] Time and frequency (suggested next): RC and RL time constants, the voltage after so many time
    constants, a filter's cutoff, rectifier ripple. Needs the quiz to ask for a transient run or an AC
    sweep, which the simulator already does.
  - [ ] More circuit kinds: Kirchhoff with two sources, a bridge, a Zener regulator, the LM317, a
    MOSFET switch, logic gates.
  - [ ] Answers by choice, not a typed number: finding the broken part (see "Break it" below), what a
    logic network outputs.
  - [ ] A difficulty setting, so someone new is not given an op-amp.
  - [ ] Hints, streaks and progress for the calculators' lessons, and for the checks.
- [ ] Predict, then run: guess a value or waveform before Run, then see how far off it was.
- [ ] Break it: a fault switch on examples (open resistor, shorted capacitor, swapped part); find
  the fault from measurements alone.
  - [ ] Fix the broken circuit: a puzzle where the learner finds the fault and repairs it.
  - [ ] Missing-value challenges: one value hidden, to be worked out from probe measurements.
- [ ] Concept cards: short guide cards ("what is a pull-up") opened from a part or a diagnostic.
- [ ] Design rule checks: missing pull-up, no decoupling capacitor, LED over its current rating.
  Extends the "why isn't this working?" checks.
- [ ] Circuit templates: a "Start from" gallery of common blocks (power supply, H-bridge,
  debounce) with values matched to the user's inputs. What "Place in circuit" could grow into.
- [ ] Standard-value snapping: round resistors and capacitors to E12 or E24 and show how far the
  results moved.
- [ ] Compare two versions of a circuit: what changed in parts and nets.
- [ ] Revision history: named snapshots of a circuit, shown with the compare item above.
- [ ] Microcontroller debugger linked to the schematic: pin changes highlight on the drawing.
- [ ] Water analogy view: a toggle that draws current as flowing water, voltage as pressure and a
  capacitor as a tank (suggested for beginners).
- [ ] Slow-motion charge flow: animated dots along wires, speed in proportion to current.
- [ ] Phasor view for AC: voltage and current phase as rotating arrows beside the scope.
- [ ] "Why did this change?": click a node for a short written chain of what sets its voltage.
- [ ] Component identification quiz: a symbol to name, and the reverse. Fits the quiz system.
- [ ] Weak-spot review: repeat the question kinds the learner gets wrong most, from the progress
  already kept in the settings.
- [ ] Step-through Arduino lessons: a small program beside the schematic, each line explained as it
  runs (builds on the debugger and breakpoints).
- [ ] Timer and PWM visualizer: what a register setting does to the pin's waveform.
- [ ] Printable progress sheet for classroom use (minor).

## Parts and libraries

- [x] Part search that understands intent ("5V regulator, 1A"): voltage and current figures are checked against data-sheet facts (`part_search.rs`: regulators, zeners, transistors and diodes so far; the figures are from memory, not yet checked against data sheets).
  - [ ] Figures for op-amps, comparators, timers and the other chips, so "dual op-amp" or "rail-to-rail" can be asked for.
  - [ ] Tell the user when nothing matches why (no 3.3 V regulator yet), not only "No parts match".
- [x] Bill of materials with supplier links and cost totals: File > Parts list has a search link per line (Mouser, Digi-Key, LCSC, Farnell) and unit prices typed by the user, remembered by part (`bom.rs`). No live prices: Dunbrec works offline.
  Not yet seen in the app: the window's column widths at larger text sizes.
- [x] User-defined parts from a SPICE subcircuit, with a generated symbol: palette button "Part from SPICE file…" (`ComponentKind::Subcircuit`, `dunbrec_core::subcircuit`). Left for later: editing a part's pins or symbol, swapping a changed definition into every placed copy, subcircuit parameters, nested user parts.
- [ ] Alternative parts: "what could replace this?", filtered by pin-out and ratings, using the
  part search.
- [ ] Datasheet-driven models: a few specs in, a working transistor or op-amp model out. (Put aside for now; it needs a decision on which parts first and whether it is a form or the assistant.)

### New parts

- [x] RGB LED, common cathode and common anode (`ComponentKind::RgbLed`: three LEDs, each lit by its own current, the glow mixes the colors). Not yet seen in the app: how the symbol and its glow look.
- [ ] Servo (needs motor mechanics: the motor is held still, no back-EMF, no speed).
- [x] DIP switch, 4-way and 8-way (`ComponentKind::DipSwitch`; double-click a switch on the drawing to flip it). Not yet seen in the app.
- [ ] Inputs: keypad, rotary encoder.
- [x] 3.3 V positive regulator: the LM1117-3.3, a low-dropout part (800 mA, about 1.2 V dropout, pins GND, OUT, IN). Its figures are fits to typical data sheet values, not yet checked against the data sheet. Others, such as the LM3940 or AMS1117 variants, can be added the same way.
- [x] Fuse (`ComponentKind::Fuse`: a resistance until it has carried too much for too long, then open for good, in a running circuit; `FuseHeat` in core is shared by the simulator and the app's `ratings.rs`, which says "blown" beside it). Not yet seen in the app.
- [x] JFET (`ComponentKind::Jfet`, N or P channel; SPICE level 1 with gate junctions and capacitances, in `semiconductor.rs`; model kinds `NJF`/`PJF`, so SPICE `J` lines import and export; the generic parts and the 2N5457, 2N5460 and J111 are our own fits to typical data sheet values, not checked). Not yet seen in the app.
- [x] Triac (`ComponentKind::Triac`, MT1/MT2/G; two SCR transistor pairs back to back in `chips::triac_circuit`; triggers in quadrants I and III only, not II and IV). Not yet seen in the app. Example: Triac lamp dimmer.
- [ ] 16×2 character LCD (HD44780): much more work than the rest.
- [ ] Examples for the LDR, thermistor, lamp and buzzer (built 12 December, none yet).

Check ratings and pin-outs against data sheets when a part is built.

### Gaps in built parts

- [ ] TIP120 diode across C-E (the real one has it; ours has none).
- [ ] Electrolytic series resistance and leakage.
- [ ] Check against data sheets, from memory today: the TL431 (about 2 V needed across it, up to
  100 mA, no temperature drift), the 74HC14 switching points (2.2 V / 1.4 V) and the CD4511's 6
  and 9 drawn without tails.
- [ ] 74HC4051 signal range set by VEE.

What is built, for reference: the electrolytic capacitor, 7812, 7815, 7905, 7912, 7915, LM337,
1N4001, 1N4007, 1N5819, BC547B, BC557B, 2N7000, IRF540N (0.14.0); 74HC595, MAX7219 (segment
current is a setting, not an ISET resistor), ULN2003, 74HC4051 (0.14.0); SCR (10 December);
74HC165, 74HC138, CD4511, 74HC151, 74HC157, 74HC14, TIP120, bridge rectifier, TL431 (12
December); LDR (lux slider), NTC thermistor (follows the circuit temperature), lamp, buzzer
(shows sound waves) and DC motor (winding only) (12 December). The model figures are Dunbrec's
own fits to typical values. The logic parts have no supply pins.

### Connectors

Each has a **Plugged in** setting naming a simulated device on the other end (agreed
5 December 2026). A supply's current limit only warns; it does not limit.

Built in 0.14.0: DC barrel jack, USB power, battery, screw terminal (2 and 3 way), pin header.

- [ ] 3.5 mm jack, mono and stereo (suggested next): tip, ring, sleeve. In: a phone playing a
  test tone. Out: headphones.
- [ ] Mains inlet: live, neutral, earth. 120 or 230 V AC.
- [ ] 6.35 mm guitar jack: tip, sleeve. A guitar pickup.
- [ ] RCA (phono): centre, shell. Line-level source or amplifier input.
- [ ] XLR: three pins. Balanced microphone.
- [ ] Speaker terminals: +, −. A 4 or 8 Ω speaker.
- [ ] BNC: centre, shell. Signal generator, scope lead.
- [ ] USB data: VBUS, D+, D−, GND. A computer. USB signalling is not simulated: D+ and D− are
  just pins.
- [ ] DB9 serial (RS-232): nine pins. A computer.

Audio sources are made-up test signals (no live input or sound files), and outputs show level
and frequency without sound.

### Controller boards

A board is one part: a chip with its usual surroundings (supply, clock, the LED on D13, USB
power) and pin headers down each side. Suggested first: Uno R3 and Nano, which most people have.

- [ ] Easiest: Uno R3 (ATmega328P; the board itself, the chip is emulated); Pro Mini (328P or
  168; the board itself); Nano (328P or 168; as above plus two more analog pins, A6 and A7, which
  Dunbrec's chip does not have yet).
- [ ] Medium to large: Mega 2560 (a larger chip in the AVR emulator); Leonardo and Micro
  (ATmega32U4, a new chip with USB built in); Nano Every (ATmega4809, different peripherals).
- [ ] Very large: Uno R4, Due, Raspberry Pi Pico (a new ARM emulator); ESP32 and ESP8266 (a new
  Xtensa or RISC-V emulator, and Wi-Fi).
- [ ] To decide, how faithful a board should be: suggested to keep power simple, with 5 V and
  3.3 V outputs that have current limits, rather than a copy of every component on the real
  board. Long runs to a board's headers suit buses.
- [ ] Shields and modules, one at a time. Feasible now: relay module, motor driver (L298N),
  ultrasonic ranger (HC-SR04), 4-digit display module. Many sensor and display modules need I²C
  or SPI first.

## Microcontrollers and engine

Unsupported today:

- [ ] SPI and I²C (`Wire`, `SPI`), EEPROM, watchdog, serial receive.
- [ ] MOSFET above level 1; more than one logic family.
- [ ] SPICE `.param` expressions, EXP/SFFM sources, `POLY` sources (not planned or agreed).
- [ ] KiCad hierarchical sheets; transformers with a split primary or two secondaries.
- [ ] Multi-file C++ builds, build cache, project search.

## Import, export and sharing

- [ ] Export to PNG, SVG or PDF, drawn tidily, for documentation.
- [ ] Export to KiCad (import exists) so a design can go on to PCB layout.
- [ ] Printable lab sheet: a circuit, its parts list and questions as a PDF handout. Builds on the
  export item above.
- [ ] Share a read-only link or single-file bundle that opens into a running simulation.
- [ ] Embed a live circuit in a web page with a lightweight viewer.
- [ ] MCP server, so an outside agent can check a design against the real simulator: a separate,
  headless binary that depends on `dunbrec_core` only, never on the app crate. Read-only and
  simulate-only: load a circuit file, run the operating point, a transient or an AC sweep, list
  the parts, run the checks, and return the results. It never writes a circuit. Kept apart from
  the in-app assistant by rule: the assistant can't call it, and it can't start or steer the
  assistant. (Proposed 20 December, not yet agreed to build.)

## Assistant

- [ ] Explain this circuit, block by block.
- [ ] Suggest improvements: a better filter value, a missing decoupling capacitor.
- [ ] Natural-language edits that go through the preview-and-Apply card, including asking for Tidy.

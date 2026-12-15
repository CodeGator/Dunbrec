# Roadmap

**The one place for features and future work.** If it is something Dunbrec could have, or has been
decided against, it is here and nowhere else. Other documents describe how things work or why they
were built that way; they hold no plans. Being listed here does not mean a thing is agreed or
planned: ask first (see HANDOFF.md). When something is built, take it off this list; what is left
of it stays as its own item.

Suggested first two: "why isn't this working?" checks, and the rest of the parameter sweeps.

## Layout and editing

_Nothing open: what was left is put aside, below._

## Simulation

- [ ] Parameter sweeps: overlaid traces, and the same for AC and transient.
- [ ] Circuit temperature: SPICE import and export (`.TEMP`).
- [ ] Temperature sweeps: resistor temperature coefficients.
- [ ] Monte Carlo and tolerance runs: the spread of results from component tolerances.
- [ ] Scope cursors and automatic measurements: rise time, RMS, frequency, THD.
- [ ] Operating-point overlay: current arrows and power on the schematic, hot parts glowing.
- [ ] Run until a condition: pause when a node crosses a threshold.

## Learning and debugging

- [ ] "Why isn't this working?" checks: floating inputs, no ground, LED without a resistor,
  shorted rails, with suggested fixes (the netlist diagnostics are a start).
- [ ] Guided lessons with a goal and automatic checking, built on the tour and examples.
- [ ] Compare two versions of a circuit: what changed in parts and nets.
- [ ] Microcontroller debugger linked to the schematic: pin changes highlight on the drawing.

## Parts and libraries

- [x] Part search that understands intent ("5V regulator, 1A"): voltage and current figures are checked against data-sheet facts (`part_search.rs`: regulators, zeners, transistors and diodes so far; the figures are from memory, not yet checked against data sheets).
  - [ ] Figures for op-amps, comparators, timers and the other chips, so "dual op-amp" or "rail-to-rail" can be asked for.
  - [ ] Tell the user when nothing matches why (no 3.3 V regulator yet), not only "No parts match".
- [x] Bill of materials with supplier links and cost totals: File > Parts list has a search link per line (Mouser, Digi-Key, LCSC, Farnell) and unit prices typed by the user, remembered by part (`bom.rs`). No live prices: Dunbrec works offline.
  Not yet seen in the app: the window's column widths at larger text sizes.
- [x] User-defined parts from a SPICE subcircuit, with a generated symbol: palette button "Part from SPICE file…" (`ComponentKind::Subcircuit`, `dunbrec_core::subcircuit`). Left for later: editing a part's pins or symbol, swapping a changed definition into every placed copy, subcircuit parameters, nested user parts.
- [ ] Datasheet-driven models: a few specs in, a working transistor or op-amp model out. (Put aside for now; it needs a decision on which parts first and whether it is a form or the assistant.)

### New parts

- [x] RGB LED, common cathode and common anode (`ComponentKind::RgbLed`: three LEDs, each lit by its own current, the glow mixes the colours). Not yet seen in the app: how the symbol and its glow look.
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
- [ ] Share a read-only link or single-file bundle that opens into a running simulation.
- [ ] Embed a live circuit in a web page with a lightweight viewer.

## Assistant

- [ ] Explain this circuit, block by block.
- [ ] Suggest improvements: a better filter value, a missing decoupling capacitor.
- [ ] Natural-language edits that go through the preview-and-Apply card, including asking for Tidy.

## Put aside (decided against, don't propose again)

- ATtiny85 (5 December 2026). The plan stays in [more-avr-chips.md](more-avr-chips.md), with
  decisions not agreed.
- More radio parts (3 December): the radio example is enough. FM broadcast frequencies are left out.
- 14 or 16 segment displays.
- A per-user installer (7 December): all-users only for now.
- Keeping KiCad's arrangement of imported circuits (3 December).
- Live sound from the speaker: wanted over a play button, but not worth the faster solver it
  needs yet.
- Noise and distortion analysis; saturating transformer cores; an ideal transformer.
- Relay bounce, sound, latching, solid-state and AC-coil relays.
- Speeding up simulation with displays (the MAX7219 counter runs at about 35 % of real speed).
- A linked 8-pin dual op-amp package: dual op-amps are one triangle per amplifier.
- Local models explaining circuits poorly is accepted: the guide says so.
- Reopening circuits at startup or when a project opens.
- Tidy selection only: redrawing just the selected parts (14 December).
- Align and distribute selected parts (14 December): the same idea as tidying a selection, which is put aside.
- A bus between two chips kept as a bus: Layout draws it as plain wires (14 December).
- A group used again as a part: groups are a collapsible box only (14 December).

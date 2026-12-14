# Roadmap

**The one place for features and future work.** If it is something Dunbrec could have, or has been
decided against, it is here and nowhere else. Other documents describe how things work or why they
were built that way; they hold no plans. Being listed here does not mean a thing is agreed or
planned: ask first (see HANDOFF.md). Tick a box when it is built, and say in which version.

Suggested first three: tidy a selection only, "why isn't this working?" checks, and the rest of
the parameter sweeps.

## Layout and editing

- [x] Layout circuit (Edit menu): redraw the whole circuit with rails, columns and new wires; Undo
  takes it back, and instrument probes follow their nets (0.17.0).
- [x] Tidy options (0.18.0): Edit > Layout circuit… asks which way the signal runs (left to right, or
  top to bottom: the drawing turned over its diagonal, rails down the left) and which nets keep a
  label (only named, every net, none). Still to do: a real top-to-bottom placement, if the turned
  one looks poor.
- [x] Smarter routing (0.18.0): a net that can't be reached is drawn first on a retry, and nets in
  crossings are tried first or last, keeping what has fewer. Crossings in the examples went from
  52 to 42, and the Binary counter can now be redrawn. Still to do: moving parts to cut
  crossings, and a cap on time for very large circuits.
- [x] Tidy for circuits it refuses today, in stages (0.18.0). None of the 38 examples is refused now
  (before stage 1 it was 13). Still refused: a bus that joins anything but a row of switches or
  lights to one chip, or a circuit of more than 150 parts.
  - [x] Stage 1 (0.18.0): parts of more than 8 pins are let in. 33 of the 38 examples are now
    drawn. A drawing is refused if a part sits on another or a wire runs through one, and the
    retry search stops after a fixed amount of work (the 74HC157 takes about 2 s in a debug
    build). Imports of SPICE and KiCad circuits with big chips are now drawn with wires too.
  - [x] Stage 2 (0.18.0): chips drawn well. A part with one pin hanging from one pin of a chip
    (the logic switches, LEDs) goes in a column beside the chip, level with its pin. Chips are
    put in the order their pins say: what is joined to a pin on the right of one goes to its
    right. The CD4511 went from 35 crossings to 0 and the 74HC157 from 29 to 0; all the drawn
    examples from 113 to 47. Not yet looked at in the app. Still open: parts with two pins, one
    on a chip pin, only follow the chip by being next to it in the order.
  - [x] Stage 3 (0.18.0): relays, and the Arduino counter. Relays are no longer refused (the relay
    driver has 2 crossings). The counter failed because 12 wires had to turn between the two
    chips in a gap of 5 columns; the gap now grows with the number of nets between two columns.
    Parts are also met depth first, so a chain (resistor, then its LED) stays together: all the
    drawn examples went from 47 crossings to 55 with two more circuits drawn. Trying the eight
    turns of a relay was tried and left out: it saved one wire for five times the time. Not yet
    looked at in the app.
  - [x] Stage 4 (0.18.0): buses. A bus that joins a row of switches or lights to the pins of a
    chip is kept: the switches (or lights) go in a column beside the chip as before, and the bus
    runs between them with a tap of each net's name at both ends, as in the hand-drawn
    examples. All 38 examples can now be laid out; the three with buses have 0, 0 and 2
    crossings. Not yet looked at in the app. Still open: any other kind of bus (between two
    chips, with more than two ends on a net) is refused, and so is turning the bus's taps off
    with "no labels" (the taps stay).
  - [x] Stage 5 (0.18.0): imports. Pins left alone are accepted (no wire or label is drawn to
    them, as in the source). The limit went from 60 to 150 parts. Speed was not the router's:
    drawing a ladder of 100 parts took 15 s and failed, because each capacitor was met after
    all the resistors and so ended up at the far end. Parts are now met with the simplest
    neighbour first, and a circuit of up to 40 parts is drawn both ways with the neater kept
    (the examples went from 57 to 53 crossings). 200 parts now take about 45 ms in a release
    build, and 800 about a second, so the limit is about how readable a long strip is, not
    time: say if you want it higher.
- [x] Wire auto-complete (0.18.0): once a wire is started at a pin, a faint wire shows the one likely
  target (nearest free pin; ground symbol for a ground pin; supply label for VCC/VDD) and Tab draws it.
  Nothing is joined without Tab. Still to do: suggestions from a wire end, not only a pin.
- [x] Hierarchical blocks (0.18.0): Edit > Group collapses selected parts to a named box with a pin where
  each outside wire meets it; expand to see inside. The parts stay in the one circuit, so the
  simulation does not change. Still to do: pins named for their nets, a group that can be used
  again as a part, and groups that survive Layout circuit.

## Simulation

- [x] Parameter sweeps, DC operating point: sweep a source, resistor or potentiometer in the DC
  transfer window, linear or log steps (0.17.0). Still to do: overlaid traces, and the same for AC
  and transient.
- [x] Circuit temperature (Simulate → Temperature… window): one setting, saved with the circuit,
  used by the operating point, scope, Bode plotter and sweeps (0.17.0). Still to do: SPICE
  import/export (`.TEMP`).
- [x] Temperature sweeps, DC (0.17.0): diodes, LEDs, BJTs, MOSFETs; resistors and capacitors do
  not change. Still to do: resistor temperature coefficients.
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

- [ ] Part search that understands intent ("5V regulator, 1A").
- [ ] Bill of materials with supplier links and cost totals (there is a parts list already).
- [ ] User-defined parts from a SPICE subcircuit, with a generated symbol.
- [ ] Datasheet-driven models: a few specs in, a working transistor or op-amp model out.

### New parts

- [ ] Outputs: RGB LED, servo (needs motor mechanics: the motor is held still, no back-EMF, no speed).
- [ ] Inputs: keypad, rotary encoder, DIP switch.
- [ ] 3.3 V positive regulator (the 7805, 7812, 7815 and LM317 are there).
- [ ] Fuse, JFET, triac.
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

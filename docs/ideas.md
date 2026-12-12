# Ideas

Features that Dunbrec could have. Add to it freely. Being listed here does not mean a thing is
agreed or planned. Tick a box when it is built, and say in which version.

Suggested first three: tidy a selection only, "why isn't this working?" checks, parameter sweeps.

## Layout and editing

- [x] Layout circuit (Edit menu): redraw the whole circuit with rails, columns and new wires; Undo
  takes it back, and instrument probes follow their nets.
- [ ] Tidy selection only: redraw just the selected parts and leave the rest alone.
- [ ] Tidy options: signal flow left to right or top to bottom, keep or drop labels.
- [ ] Smarter routing: fewer wire crossings, rip up and reroute stubborn nets.
- [ ] Tidy for circuits it refuses today: relays, parts with more than 8 pins, unconnected pins,
  buses, more than 60 parts.
- [ ] Align and distribute selected parts.
- [ ] Wire auto-complete: drag from a pin and suggest where it goes (nearest compatible pin, a rail).
- [ ] Hierarchical blocks: collapse a selection into a sub-circuit with its own symbol.

## Simulation

- [x] Parameter sweeps, DC operating point: sweep a source, resistor or potentiometer in the DC transfer window (linear or log steps). Still to do: overlaid traces, and the same for AC and transient.
- [x] Circuit temperature (Simulate → Temperature… window): one setting, saved with the circuit, that the operating point, scope, Bode plotter and sweeps all use. Not yet in SPICE import/export (`.TEMP`).
- [ ] Monte Carlo and tolerance runs: the spread of results from component tolerances.
- [x] Temperature sweeps, DC: sweep the temperature in the DC transfer window (diodes, LEDs, BJTs, MOSFETs; resistors and capacitors do not change). Resistor temperature coefficients still to do.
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

See also [parts-wishlist.md](parts-wishlist.md) for parts and boards.

## Import, export and sharing

- [ ] Export to PNG, SVG or PDF, drawn tidily, for documentation.
- [ ] Export to KiCad (import exists) so a design can go on to PCB layout.
- [ ] Share a read-only link or single-file bundle that opens into a running simulation.
- [ ] Embed a live circuit in a web page with a lightweight viewer.

## Assistant

- [ ] Explain this circuit, block by block.
- [ ] Suggest improvements: a better filter value, a missing decoupling capacitor.
- [ ] Natural-language edits that go through the preview-and-Apply card, including asking for Tidy.

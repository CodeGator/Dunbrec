# Adding the ATmega168 and the ATtiny85

*Design document, written 2026-12-01 on the 0.10.0 branch. It follows the
"Phase D: more chips" note in [`mcu-firmware-development.md`](mcu-firmware-development.md). Each
phase below is meant to be picked up on its own, in order.*

**Built (2026-12-03, 0.13.0): Phases 0 and 1.** `Chip` is in `dunbrec-core`, the emulator is
`Avr`, and the ATmega168 figures were checked against avr-libc's `iom168p.h`. The user chose to
go on to the ATtiny85 afterwards, in stages (Phases 2 to 4). Left from Phase 0 for Phase 2,
since both chips so far have the same 20 pins: `PIN_COUNT`, the pin names and "analog channel is
pin minus 14" are still fixed. The "today" section below describes the code before Phase 0.

Register addresses, vector counts and peripheral details below come from memory of the datasheets,
not from reading them again. **Check each one against the datasheet before coding it**, as
`periph.rs` does for the ATmega328P.

## Goal

Dunbrec runs one chip today: an emulated ATmega328P (Arduino Uno and Nano). Add two more:

| | ATmega168 | ATtiny85 |
|---|---|---|
| What it is | The ATmega328P's older, smaller sibling (Arduino Diecimila, old Nano, Pro Mini) | An 8-pin chip for tiny projects (Digispark, hand-built circuits) |
| Flash / SRAM | 16 KB / 1 KB | 8 KB / 512 B |
| I/O pins | The same 20 | 6 (PB0 to PB5) |
| Difference from the 328P | A parameter change | A different chip: new memory map, new peripherals, a trimmed instruction set |
| Size | **S** | **L**, in several phases |

Do the ATmega168 first. It is nearly free, and the chip table it needs is also what the ATtiny85
needs.

## What is hard-coded to the ATmega328P today

This is the work in Phase 0. Verified in the code on 2026-12-01.

- `dunbrec-mcu/src/avr.rs`: the type `Atmega328p`, `FLASH_BYTES` (32 KB), `DATA_SIZE` (`0x900`),
  `RAMEND`, `PIN_COUNT` (20), `PIN_NAMES`, `ARDUINO_NAMES`, `DEFAULT_CLOCK` (16 MHz).
- `dunbrec-mcu/src/periph.rs`: every register address (`reg::PORTB` and so on) as a constant, and
  the peripherals themselves: ports B/C/D, timers 0/1/2, ADC, USART transmit, pin-change and
  external interrupts.
- `avr.rs`: an interrupt jumps to `vector * 2` (two words per vector, as on parts with 16 KB or
  more of flash).
- `isa.rs`, `disasm.rs`, `asm_text.rs`, `asm.rs`: register and I/O names, `RAMEND`, and vector
  names are for the 328P only. The builder API `asm::mem` has the 328P's addresses.
- `programs.rs`, `demos.rs`: the built-in demo programs use the 328P's addresses.
- `arduino.rs`: `FQBN = "arduino:avr:uno"`, and the build cache is keyed by sketch text only.
- `dunbrec-core/src/schematic.rs`: `ComponentKind::Mcu { firmware, clock }` has no chip choice.
  The pin list `MCU` is the 20 Arduino-ordered pins. `DEFAULT_MCU_CLOCK` is 16 MHz.
- `dunbrec-sim/src/mcu.rs`: `PIN_COUNT`, "analog channel is pin minus 14", and input thresholds
  for a 5 V supply.
- `dunbrec-app`: the symbol (`symbols.rs`), library entry (`library.rs`), parts list
  (`parts_list.rs`), the "ATmega328P" labels in `properties.rs`, and the `atmega328p` part word
  in `part_edits.rs` (also what the AI assistant types).

## Cross-cutting design

### A chip table, and `Mcu { chip, ... }`

Add a `Chip` enum (`Atmega328p`, `Atmega168`, `Attiny85`) and a static description per chip:

- name for display and for the circuit file (a stable word such as `atmega168`);
- flash size, data-space size and `RAMEND`;
- interrupt vector count and vector spacing in words (1 or 2);
- pin list: port name, Arduino name, and which pins have an ADC channel (and its number);
- which instructions it has (see "Instruction set" below);
- default clock, allowed clocks, and its Arduino board name for `arduino-cli`.

`ComponentKind::Mcu` gains `chip: Chip` with `#[serde(default)]` returning `Atmega328p`, so
**every existing circuit file loads and behaves exactly as before**. Skip writing the field when
it is the default (`skip_serializing_if`), so a circuit that uses only the 328P is saved exactly
as it is now and older versions can still open it. Test the round trip.

The emulator type stays one type if the two ATmega chips and the ATtiny85 can share the CPU
core, with the chip table plus a per-chip peripheral set behind it. Rename `Atmega328p` to `Avr`
(it is public, but only the simulator uses it). Whether the peripherals are one module with
per-chip register maps or one module per chip is a Phase 2 decision (see there).

### Pins are a list, not "20"

Replace `PIN_COUNT` by `chip.pins().len()`. The simulator's node list, `inputs()`, `sync_inputs`,
the symbol, the circuit-file pin names and the parts list all become length-driven. The analog
channel for a pin comes from the table, not "pin minus 14".

### Tests

- Run the existing ATmega328P tests unchanged after Phase 0. They are the proof that nothing moved.
- Where behaviour is shared (timer modes, ADC, serial), run the same test against each chip that
  has the peripheral.
- Chip-specific tests: memory limits, vector placement, instructions the chip lacks, and each
  new peripheral.
- No compiler is needed for any of this; tests use the `Asm` builder and the text assembler.
  Compiled-sketch golden tests wait for a toolchain, as already noted in `HANDOFF.md`.

## Phase 0: the chip table (size M, no change in behaviour)

1. Introduce `Chip` and its table with the ATmega328P as the only entry, and move the constants
   listed above behind it.
2. Make `PIN_COUNT` a property of the chip everywhere it is used.
3. Add `chip` to `ComponentKind::Mcu` with the default and the circuit-file round trip.
4. Make the symbol, library entry, parts list and `part_edits.rs` read the chip name from the
   part. The `atmega328p` word keeps working.

Done when: all existing tests pass without edits (other than the constructor change), and
opening and saving an old circuit file produces an identical file.

## Phase 1: ATmega168 (size S)

The ATmega168 has the same peripherals, the same register addresses and the same 20 I/O pins as
the 328P. What differs:

| | ATmega328P | ATmega168 |
|---|---|---|
| Flash | 32 KB (`0x4000` words) | 16 KB (`0x2000` words) |
| SRAM | 2 KB, `RAMEND = 0x08FF` | 1 KB, `RAMEND = 0x04FF` |
| Vectors | 26, two words each | check: the same 26, two words each |

Steps:

1. Add the table entry. Flash size and data size make the rest follow.
2. The hex loader rejects images larger than the chip's flash.
3. Accesses above `RAMEND`: follow whatever the emulator does today for addresses past the
   328P's 2 KB, so both chips behave the same way (check `avr.rs` and note it in the tests).
4. `RAMEND` and the register-name table in the text assembler follow the chip.
5. Boards for `arduino-cli`: the `arduino:avr` core already has Nano with the ATmega168
   (`arduino:avr:nano:cpu=atmega168`), Pro Mini and Diecimila. Confirm the exact names with
   `arduino-cli board listall`. Use the Nano one. The build cache key gains the chip.
6. Default clock 16 MHz (the 168 boards are 16 MHz; 8 MHz stays a clock setting).
7. The part shows as "ATmega168" and has the same 20 pins, so sketches and circuits move between
   the two chips by changing one property.

Tests: the 328P timer, ADC, serial and interrupt tests run against the ATmega168 too; a program
that writes the last SRAM byte works and one above it is flagged; an image of 20 KB is rejected;
a circuit file saved with the ATmega168 opens with it.

Done when: the blink demo and a built sketch both run on the ATmega168, and changing the chip
property back and forth keeps the wiring.

## Phase 2: ATtiny85 core, ports and Timer0 (size M to L)

This is the first phase that is a different chip. A circuit of LEDs and buttons can run, with
assembly written in the code panel or a loaded hex file.

### What differs from the ATmega328P

| | ATmega328P | ATtiny85 |
|---|---|---|
| Package | 28 pins, 20 usable I/O | 8 pins, 6 I/O (PB0 to PB5), plus power |
| Flash / SRAM | 32 KB / 2 KB | 8 KB (4096 words) / 512 B |
| Data space | I/O to `0xFF`, SRAM from `0x100` | registers `0x00` to `0x1F`, I/O `0x20` to `0x5F`, SRAM from `0x60`, `RAMEND = 0x025F` |
| Vectors | 26, two words each | 15, **one word each** (`rjmp`) |
| Instruction set | `avr5` | `avr25` |
| Serial hardware | USART | none; it has the USI instead |
| Timers | 8-bit T0, 16-bit T1, 8-bit T2 | 8-bit T0, 8-bit T1 (a different kind) |
| Clock | external crystal, 16 MHz on Uno | internal RC, 8 MHz (1 MHz by default from the factory) |

### Instruction set

The ATtiny85 has no `JMP`, `CALL`, or the `MUL` family. It has `MOVW` and `LPM Rd, Z`. Relative
jumps and calls wrap around the 8 KB flash.

- Mark each entry in the `isa.rs` table with the instruction set it belongs to, and give each
  chip a level. The emulator faults on an instruction the chip does not have, as it already does
  for undefined words, and the disassembler shows it as `.word`.
- Interrupt entry jumps to `vector * spacing`, with spacing from the chip table (this is the
  only place `vector * 2` is hard-coded).
- Return addresses on the stack are two bytes on both chips; check this when adding the tests.
- Add a test that exhaustively compares the table against the emulator for the ATtiny85, as the
  328P test does for all 65,536 words.

### Memory map and peripherals: one module per chip

The ATtiny85's peripherals are not just at different addresses; several work differently (below).
Recommend **a separate peripheral module for the ATtiny85** (`periph_tiny85.rs`) next to
`periph.rs`, behind one small interface the CPU core calls (read a register, write a register,
tick, pending interrupt, acknowledge). That is less risky than turning `periph.rs` into a table
of per-chip special cases, and the ATmega168 uses `periph.rs` unchanged.

### Ports and interrupts

- Port B only. `PINB`, `DDRB` and `PORTB` at I/O addresses `0x16`, `0x17`, `0x18`. Writing a 1 to
  `PINB` toggles `PORTB` as on the 328P.
- Internal pull-ups, as today.
- INT0 on PB2 (`GIMSK`, `MCUCR` sense bits) and pin-change interrupts on PB0 to PB5 (`GIMSK`
  `PCIE`, `PCMSK`).
- Sleep control is in `MCUCR` (not `SMCR`).

### Timer0

An 8-bit timer with two compare outputs, OC0A on PB0 and OC0B on PB1: normal, CTC, fast PWM and
phase-correct PWM, as on the 328P's Timer0. The registers differ: `TIMSK` and `TIFR` are shared
with Timer1, and the register addresses are different. This is what `millis()` and `delay()`
use in the Arduino core for this chip, so it must be right before any sketch runs.

### Pins and the part

- Name the pins `PB0` to `PB5`, and let the circuit-file pin parser also accept `D0` to `D5`.
  Do not use the Uno's `D13`-style names: the numbering depends on the Arduino core.
- Symbol: an 8-pin chip, with power pins implicit (as for the 328P).
- **PB5 is the reset pin** on a factory chip. See "Decisions" below.

### Assembly and demos

- `asm_text.rs`: a register and I/O name table per chip (`PORTB` is I/O `0x18` here, `0x05` on the
  328P), `RAMEND`, and vector names (`OVF0addr`, `INT0addr` and so on).
- Real tutorials use `.include "tn85def.inc"`; the assembler accepts but ignores `.cseg`
  and `.device`, and rejects `.include`. The built-in names make the include unnecessary; give a
  clear error that says so.
- `programs.rs`: a built-in blink for the ATtiny85 (the 328P ones use the 328P's addresses).

Done when: a built-in blink and a button-to-LED demo run on the ATtiny85, written in the code
panel as assembly; Timer0 `delay`-style timing is cycle-exact against hand-computed counts; the
chip table test for the instruction set passes.

## Phase 3: ATtiny85 ADC and Timer1 (size M)

### ADC

A 10-bit ADC on four channels: ADC0 on PB5, ADC1 on PB2, ADC2 on PB4, ADC3 on PB3. The `ADMUX`
layout differs from the 328P's (the reference select bits are split, with `REFS2` in a different
place). References: VCC, internal 1.1 V, internal 2.56 V. Skip the differential and gain
channels and the temperature sensor at first; reading them should fault clearly or return a
documented value, not silently give nonsense.

The simulator gets analog values per channel from the chip table's pin-to-channel map (this is why
Phase 0 removes "pin minus 14").

### Timer1

Not the same as the 328P's 16-bit Timer1: it is 8-bit with its own registers (`TCCR1`,
`TCNT1`, `OCR1A`, `OCR1B`, `OCR1C`, `GTCCR`), two PWM outputs on OC1A/OC1B (and their
inverted pins), and prescalers up to 16384. It can also be clocked from a 64 MHz PLL.

- First: the CPU-clocked Timer1 with CTC on `OCR1C`, PWM on A and B, and overflow and compare
  interrupts. That covers `analogWrite` on PB1 and PB4 in the Arduino core.
- Later, only if wanted: the PLL clock.

Done when: a program reads a potentiometer on PB2 and sets PWM on PB1, and the same behaviour as
the existing `pot-pwm-serial` demo (without the serial part) is visible in the scope.

## Phase 4: Arduino C++ for the ATtiny85 (size S to M; needs the toolchain)

The `arduino:avr` core does not include the ATtiny85. Two cores do:

- **ATTinyCore** (maintained, current): add its URL to `arduino-cli`'s additional board manager
  URLs, then `arduino-cli core install ATTinyCore:avr`. Board is `attinyx5` with chip 85.
- The older "attiny" core from the MIT High-Low Tech group: simpler, no longer maintained.

Recommend ATTinyCore. Confirm board and option names with `arduino-cli board listall` on a machine
that has it; the names in the doc will go stale.

Changes in `arduino.rs`:

- The board name (FQBN) comes from the chip and from the clock setting, not one constant. Cache
  key = sketch text + chip + clock.
- A missing core gets a clear message with the two commands to run, as the AVR core does today.
- The part's clock property needs presets: 1 MHz, 8 MHz (the Arduino default for these chips) and
  16 MHz (PLL). The existing note "must match what the firmware was built for" becomes more
  important; consider checking the build's `F_CPU` against the clock when the build output
  includes it.

Done when: a Blink and an analogRead sketch build for the ATtiny85 and run correctly.

## Phase 5: optional extras for the ATtiny85 (each its own item)

- **Serial output.** The chip has no USART. Sketches use a software serial library that bit-bangs
  a pin. The Serial monitor window reads the USART buffer today, so these sketches would show
  nothing. Option: a decoder on a chosen pin and baud rate that feeds the same monitor. (The
  waveform is already simulated, so the scope shows it.)
- **USI** (the shared serial interface used for I2C and SPI libraries on this chip).
- **Watchdog**, and **EEPROM** (512 B on both new chips; the 328P emulator has neither either).
- **Supply voltage.** The ATtiny85 is often run at 3 V or 3.3 V; Dunbrec treats every
  microcontroller as 5 V. A "supply voltage" property would change pin levels, input thresholds
  and the ADC's reference. It also fits the ATmega chips.

## Decisions to confirm before Phase 2

1. **PB5 on the ATtiny85.** Out of the box it is RESET, and using it as I/O needs a fuse that
   most hobbyists can only set with special programming hardware. Options: (a) expose all six
   pins and say so in the part's notes; (b) expose PB0 to PB4 only; (c) a "use reset pin as I/O"
   property, off by default. Recommendation: (c), because it models the real chip and costs
   little.
2. **Supply voltage.** Do it in Phase 5, or alongside Phase 2? Recommendation: Phase 5, so the
   ATtiny85 first works the same way as the existing chip.
3. **ATtiny85 serial.** Pin decoder (more work, useful) or leave to the scope (nothing to build).
   Recommendation: leave it until someone writes a sketch that needs it.
4. **Pin names for the circuit file and AI assistant.** `PB0` with `D0` as an alias (recommended),
   or `D0` only.
5. **ATTinyCore versus the older attiny core** for builds: recommendation above.
6. **Whether the ATmega168 is worth shipping alone.** It can go out in a release without any of
   the ATtiny85 work. Recommendation: yes; it also proves the chip table.

## Order and cost summary

| Phase | Size | Needs | Gives |
|---|---|---|---|
| 0 chip table | M | nothing | no visible change; the ATmega168 and ATtiny85 become possible |
| 1 ATmega168 | S | Phase 0 | a second chip, builds with the existing toolchain |
| 2 ATtiny85 core, ports, Timer0 | M to L | Phase 0 | ATtiny85 running assembly and hex files |
| 3 ATtiny85 ADC and Timer1 | M | Phase 2 | analog input and PWM |
| 4 ATtiny85 Arduino builds | S to M | Phase 2 and 3, a toolchain with the extra core | the usual sketch workflow |
| 5 extras | each S to M | as noted | serial, USI, supply voltage |

Phases 0 and 1 can ship as one release. Phases 2 and 3 are the bulk of the work; Phase 4 is
mostly plumbing once Phase 3 lets a real sketch run.

## When updating the app

Per the project's habits: the user guide and the Properties notes should describe each new chip
(and that the clock must match the firmware); the README stays a short summary and gets a line
only if the chip list there changes; `HANDOFF.md` gets the status and any trap found, not a diary.

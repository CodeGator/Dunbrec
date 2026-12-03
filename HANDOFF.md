# Dunbrec — handoff

Where the project stands, what was decided and what is open. How the code works is in
[docs/development.md](docs/development.md).

**Keep this file short:** replace lines rather than adding sections. No history, test steps or
quotes; git has those.

## Status (2026-12-02)

- **0.11.0** is released and published. **0.12.0** is on branch `0.12.0`.
- Open to pull requests since 2026-11-30, with GitHub rules and settings to match (see the
  development notes). Not yet tried with a request from an outside fork.
- **Everything in 0.7.0 to 0.9.0** is reported by the user as tested and working (2 December).
- In 0.10.0 the user has also tried, and found working (2 December): the project panel after a
  change of program, breakpoints, a rename to a taken name, re-importing a SPICE export that
  holds a chip, and running a program file from the project.
- In 0.11.0 the user ran the app after the changes (2 December): simulation states and the
  last build looked good, and a breakpoint now scrolls into view. The "Calculating" message
  looked good with an artificially slowed DC calculation (3 December, on 0.12.0).
- Relay figures checked against data sheets (3 December): coil resistances and thresholds match
  Songle's SRD (0.36 W), and the switching times are within its 10 ms limits. It gives no
  inductance; Dunbrec's are a quarter to a half below those of Omron's G5V-2-H, a different
  relay with the same resistances. Left as they are.
- **The 30 November audit** is a private report in `docs/` (not in Git; keep its details out of
  this file and commit messages). The user asked for the fixes to be made for them: most are
  done and released in 0.9.0 to 0.11.0; a few reorganisations are only partly done, by the user's
  choice. The report records the state of each item.
- In 0.12.0 a circuit file given at start now opens in the project that lists it, if that is
  in its folder or above (`project::listing`). The user saw it work (3 December) with the build
  started with a circuit file; not yet by double-click, which needs it installed.
- With 0.11.0 installed, the user found (3 December) that both file types show Dunbrec's icon,
  that double-clicking a project file opens the project, and that a circuit file starts
  Dunbrec. Not tried: installing afresh and uninstalling.
- 0.12.0 adds the LM358, LM393 and TLC555, built from TI's data sheets and checked by tests;
  not yet tried in a window.
- The assistant can make a new program file for a chip (`dunbrec-newfile`); the user tried it
  and it looked good (3 December).
- 839 tests pass (4 ignored), with ngspice and without; clippy and fmt clean.
  Rust 1.99 (edition 2024, MSRV 1.90), Windows 11.

## Building and releasing

```sh
cargo run --release -p dunbrec-app -- --example 12   # examples 1–21
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
```

- Work branches are named after the version and merged into `main`.
- "Release to GitHub", asked by the user, means all of these, without stopping to ask between
  them: merge into `main` and push `main:release`; wait for the workflow to draft the release;
  check its assets and checksums; publish it (`gh release edit v<version> --draft=false
  --latest`); branch the next version (next minor number unless told otherwise) from `main`, bump
  the version, update this file and push the branch; move open pull requests to it
  (`gh pr edit <number> --base <version>`); then delete the old version branch, here and on
  GitHub. Stop and say so if a check fails.
- Delete it only if no open pull request targets it and all its commits are in `main`. GitHub's
  rule "No force push or deletion" blocks this for everyone: add that one branch to the rule's
  exclusions, delete it, and remove the exclusion again, even if deleting failed.
- Pushing to `main`, `release` or a version branch uses the admin bypass of GitHub's rules, which
  Git reports; that is expected. A published release and its tag can't be changed.

## Decisions (agreed with the user)

**General**

- egui/eframe and our own Rust engine; ngspice is a development reference only, never shipped.
- Publisher CodeGator; GPL-3.0-only. Own AVR emulator, ATmega328P first.
- Nothing is copied from the `storytold` organisation's repositories (copyright). The one copied
  file, the release workflow, was rewritten in 0.7.0; older commits and tags still hold it.
- Explain technical options in plain terms, recommend one, and get agreement before planning it.
- No roadmap document: what is open is listed here. If one is wanted, it gets its own file.
- Feedback comes through GitHub Issues. Pull requests are taken, against the current version
  branch, under GPL-3.0-only: no sign-off or contributor agreement. Contributors get no write
  access.
- Never build, run or open in an editor an outside pull request's code before reading it.
- The README stays a summary with screenshots. The user guide is in the app (Help > User guide,
  `guide.rs`): change it along with what it describes.
- Don't search the user's personal folders, or drive their mouse or keyboard, without asking.
  Window screenshots are fine.

**Interface**

- The user has poor eyesight: questions are large message boxes (`dialog.rs`), never small inline
  forms; one text-size setting scales everything.
- Destructive questions highlight the safe button. There is one unsaved-changes question.
- Nothing is reopened at startup: no project, no circuits.
- Add a person to `CONTRIBUTORS.md` only with their agreement.
- Updates are checked for only from Help > Check for updates, never at startup. It opens the
  release's download page; Dunbrec downloads and installs nothing.
- Examples are chosen in a large window, categories on the left, not from a submenu.
- People mustn't have to hunt for parts: palette groups say what a part is, never what circuit it
  is for (examples may be grouped that way); each part is listed once, and other names and uses
  are search words.
- The parts list prints through the web browser, has one line per value, and lists sources and
  other simulation-only items apart. No CSV file unless asked.
- The menu bar shows on the Projects screen too, with only the project items, Settings, Quit and
  Help live and the other headings greyed; add no buttons to that screen for what a menu does.
- Instruments never dock. Popped-out window positions are not remembered, on purpose.
- No close-all buttons on tab bars. No "New folder" or File > New submenu; program files are made
  from a chip's properties.
- Problems with a circuit's files are reported only once it is open.
- Dropping a part keeps the Place tool. Releasing Ctrl drops an unfinished wire.
- Build and Run save first.
- A new project gets a folder of its own unless the user unticks it.
- A circuit or source file new to a project asks to be saved into it at once ("Save" or
  "Not now"), instead of waiting for a manual save.
- Imported circuits are drawn with wires (up to 60 parts); KiCad's arrangement is not kept.

**Files**

- What a chip runs is always a file the user can see.
- Source files are read, written and deleted only inside the project folder (strict).
- Files no chip runs are greyed at the bottom of the project, with no heading, and stay editable.

**Assistant**

- Nothing changes until the user presses Apply.
- Added parts should be drawn with wires, not just joined by labels. A suggestion that reports
  success but does not do what was asked is the worst kind of fault.
- Another provider or model starts a new conversation, without asking.
- Claude Code's terms: the user judged that Dunbrec meets them; don't raise it again. Keep to the
  conditions: an unmodified Claude Code, each user's own sign-in and billing, no handling of
  Claude.ai credentials, no sign-in method blocked (never `--bare`), no Anthropic names or logos
  as our own.

**Parts**

- Transformers are two coupled coils: no saturating core, no ideal version.
- Radio: the user wants to build radio circuits. The first set (above) was agreed. Proposed,
  not agreed: a quartz crystal, a JFET, a tapped coil, a spectrum view and oscilloscope settings
  faster than 1 µs a division; later a mixer chip. FM broadcast frequencies are left out. Test
  that a crystal oscillator starts and is on frequency before promising it.
- The antenna makes up its stations; its other end is ground.
- Relays are electrically real (coil resistance, inductance, pull-in, drop-out, switching
  times), with SPDT or DPDT contacts. Left out: bounce, sound, latching, solid-state and
  AC-coil relays. SPICE export writes the contacts at rest.
- Dual op-amps are placed one triangle per amplifier: no 8-pin package, no linked U1A/U1B.
- Noise and distortion are not analysed.
- The microphone is an electret that hears a sine wave. No live input, no sound files.
- The speaker makes no sound, for now: live sound is wanted over a play button, and is not
  worth the faster solver it needs yet (measurements in the development notes).

**Displays**

- LEDs are electrically real. No 14 or 16 segment display (don't propose it).
- Simulation speed with displays is acceptable; don't work on it unasked.

## Open items

1. **ngspice cross-check** (`ngspice_tests.rs`: every exportable example and a powered 7805):
   DC voltages and currents agree to 0.1 %, AC to 0.2 %, transients to 0.5 % RMS (`#[ignore]`d,
   about 40 s; also three examples with a changing source). Currents of chips
   (subcircuits) and AC from an antenna are not compared. A MOSFET imported from a netlist gets
   the size SPICE would give it, except in a Dunbrec export, where one left out means 1. The diode reads `NBV` as ngspice does;
   neither program uses `IBVL` and `NBVL`, and Dunbrec ignores the recombination current `ISR`
   and `NR` (nanoamps).
2. **Real Arduino firmware tests** (need `arduino-cli`; about a minute) now cover `millis`,
   `analogWrite` and `analogRead`, `Serial`, `attachInterrupt` (both pins, all modes), Timer1
   interrupts, `tone`, `pulseIn` and `shiftOut`. Not covered: pin-change interrupts, Timer1 input
   capture, PWM on pins 9 and 10, `Wire` and `SPI` (unsupported).
3. **Assistant:** agreed 3 December: (a) wires, not labels, for added parts of up to 8 pins
   (built; the user tried it and it looked good); (b) not built, rewiring: move one pin of a part already there to
   another net, replacing only that pin's own wire, and refusing if other connections would be
   disturbed. Each tried by the user before it is committed. Also open: no logic analyser data
   in its context; local models are weak at explaining circuits (untried idea: give them each
   net with everything on it).
4. **A 555 or TLC555 oscillator never starts** unless its timing capacitor is given a starting
   voltage (a real one starts by itself); the examples give one. Not fixed.
5. **MCU firmware:** phases A–C built, D (more chips) not. See
   [docs/mcu-firmware-development.md](docs/mcu-firmware-development.md).
6. **Not supported:** SPI, I²C, EEPROM, watchdog, serial receive; temperatures other than 27 °C,
   MOSFET above level 1, more than one logic family; KiCad hierarchical sheets, SPICE `.param`
   expressions, EXP/SFFM sources; saturating cores, SPICE `K` couplings that make no transformer
   Dunbrec has, and KiCad transformers with a split primary or two secondaries.
7. **Projects:** no multi-file C++ builds, build cache or search; a chip's program list shows
   only files its circuit already has. A circuit waiting on the Projects screen is not opened by opening a project there.
8. **Small fault, not fixed:** source text boxes take their id from the file name alone, so
   same-named open files may share a cursor and undo (untested).
9. **Unexplained:** once, saving after a Notepad change asked no question and kept Dunbrec's text;
   it did not happen again. If it does, record the file's changes while repeating the steps.
10. **Responsiveness:** the DC operating point is calculated on its own thread
    (`open_circuit.rs`, one at a time per circuit). The netlist, the voltage-tag places, Run's
    first solve and reading the project's files are still on the interface thread: move them
    only if sluggishness shows, and agreed first.
11. **Plain inductors with diodes (suspected, untested):** they may take many tiny steps or fail
    as "singular", as transformers did before they were guarded (see the development notes).
    A relay's coil with its diode is guarded and tested.
12. **SPICE import skips `POLY` sources** with a warning, so another maker's op-amp model that
    holds them will not work. Supporting them is not planned or agreed.
13. **A logic input on a voltage that jumps** (suspected, untested): a threshold close to
    one end of the jump may end the run as "timestep too small" (see Relays in the
    development notes).

## Offered, not agreed (ask first)

- Warn on an assistant card when new parts join nothing but ground.
- Warn when a chip pin carries more than 20 mA.
- Fan chains on neighbouring pins into evenly spaced rows.
- Crash recovery: keep a copy of unsaved work.
- Keep KiCad's own arrangement when importing.
- A second power supply example, using the centre-tapped transformer and two diodes.
- Ask to add a circuit file opened from outside the project (today it is not asked about).

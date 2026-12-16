# Dunbrec — handoff

Where the project stands, what was decided and what is open. How the code works is in
[docs/development.md](docs/development.md).

**Keep this file short:** replace lines rather than adding sections. No history, test steps or
quotes; git has those.

## Status (2026-12-15)

- **0.19.0** is released and published (16 December). **0.20.0** is on branch `0.20.0`. Parts and libraries work, committed and not yet tried in the app by the user:
  part search with voltage and current (`part_search.rs`, "5V regulator, 1A"; the figures are from memory, not checked against data sheets);
  the parts list as a bill of materials (`bom.rs`: supplier search links, typed unit prices kept in the settings, cost totals, no live prices);
  and parts made from a SPICE subcircuit (`ComponentKind::Subcircuit`, `dunbrec_core::subcircuit`, palette button "Part from SPICE file…", "My parts" in the settings; file version 2).
  Also the triac (`Triac`, `chips::triac_circuit`; quadrants I and III only; not yet seen in the app, no example yet), the JFET (`Jfet`, `ModelKind::Njf`/`Pjf`, `semiconductor::Jfet`; drawn with an arrow gate: not yet seen in the app; the 2N5457, 2N5460 and J111 are our own fits, not checked against data sheets), the fuse (`Fuse`, `FuseHeat`; blows in a transient run, says "blown" beside it via `ratings.rs`: not yet seen in the app; the blow times are a chosen model, not data sheet curves), the 4- and 8-way DIP switch (`DipSwitch`; double-click one switch to flip it: not yet seen in the app), the RGB LED (`RgbLed`, drawn and glowing in mixed colours: not yet seen in the app) and the LM1117-3.3 regulator (`RegulatorPart::Lm1117x33`; figures from typical data sheet values, not checked; no example yet).
  Datasheet-driven models are put aside by the user. Next on the roadmap: the rest of the "New parts" list.
  In 0.18.0 (the layout work was seen in the app only in part): Edit > Layout circuit… asks for the flow and the labels (`tidy::Options`, kept in
  settings) and draws every example (39) and imports of up to 150 parts, with chips, relays, buses of
  switches or lights, and parts of one or two pins beside a chip; other buses become plain wires.
  Wire suggestion (`suggest.rs`, Tab accepts) and Edit > Group (collapsible box, `Schematic::groups`,
  file version 2) are in too. Menus show key bindings in a column. The roadmap holds nothing open for layout.
- In 0.17.0: the installer asks for a folder, later versions keep it, and `updates/install.rs`
  reads it from the registry. The user tried a 0.16.99 test installer and it works (7 December);
  keeping the folder through an update is not yet tried.
- Also in 0.17.0: equations in the assistant (`math.rs`: our own reader of common LaTeX; text
  within a sentence, drawn on their own lines). Not yet tried by the user with a real answer.
- Also in 0.17.0 (12 December, not yet tried by the user): Edit > Layout circuit (redraws rails, columns and
  wires; Undo restores; probes follow their nets); the DC transfer window sweeps a resistor or
  potentiometer, or the temperature; a circuit temperature (Simulate > Temperature window, saved
  with the circuit, shown in Celsius or Fahrenheit by a setting) used by the operating point, scope,
  Bode plotter and sweeps. Diodes, LEDs, BJTs and MOSFETs follow it; resistors and capacitors don't.
  Not in SPICE import/export (`.TEMP`).
- Also in 0.17.0 (12 December, not yet tried by the user): the 74HC165, 74HC138, CD4511, 74HC151,
  74HC157 and 74HC14 (`ComponentKind::LogicIc`). The CD4511's 6 and 9 without tails and the 74HC14's
  2.2 V / 1.4 V switching points are from memory, not checked against data sheets. Six examples
  use them (29 to 34; two use a bus). Their layouts have not been looked at in the app.
- Also in 0.17.0 (12 December, not yet tried by the user): the TIP120 (a library transistor), the bridge
  rectifier (`BridgeRectifier`) and the TL431 (`Tl431`), the last two made from a chip circuit as the SCR
  is. Their figures are fits to typical data sheet values. Examples 35 to 37 use them; example 38 is a TIP120 motor driver with a flyback diode (the motor is the held-still `DcMotor`); the triac lamp dimmer (`triac_dimmer`, Power supplies) is also new. Not looked at
  in the app.
- Also (12 December, not tried in the app, no examples yet): `Ldr`, `Thermistor`, `Lamp`, `Buzzer` and
  `DcMotor`. The LDR and thermistor are resistors set at build time (lux slider; the circuit temperature).
  The lamp and buzzer are fixed resistors; the motor is a winding (R + L) with no back-EMF. No servo.
- Also in 0.17.0: an example or import given on the command line is said to be waiting on the
  Projects screen (it was silently held there before).
- In 0.16.0, released (7 December): one-click self-updating (`updates/`, `app/update.rs`). The user did a real update
  from a 0.14.99 test installer and it works (7 December); the update window was then restyled
  after Adua's. The released 0.15.0 can't reopen files, so reopening after a successful update
  shows for real only after the release following 0.16.0.
- Also in 0.16.0: Run or Build without the Arduino tools offers to install them
  (`arduino/setup.rs` with `winget`, `app/tools.rs`). The user did a real install and it works
  (7 December). Tests use a stand-in installer.
- In 0.15.0, released (6 December): the welcome tour and a look shared with Adua. The user
  liked how both look. Not confirmed by the user: that the tour starts by itself at a first
  start (tests, and a cleared setting, only).
- The tour (`tour.rs`, `app/welcome.rs`): dimmed window, a card beside one highlighted part at a
  time, 9 cards on a temporary example project that is deleted at the end. From Help > Welcome
  tour and Preferences > General (the first page), which can also set it for the next start.
- The look (`style.rs`, Segoe UI in `fonts.rs`) is Adua's dark palette, corners, shadow,
  selection blue, button padding and wheel speed, with a light theme in the same shapes.
- In 0.14.0, found working by the user in the app (5 December): buses (a tap is a net label standing
  on a bus; a circuit with one is file version 2), and the examples on the project's
  right-click menu. Left for later: probing or showing a whole bus, dragging a bus end, buses
  from KiCad.
- New in 0.13.0 and found working by the user (3 December): crash recovery, even rows for
  matching chains, the ATmega168, the spectrum analyser and the opto-coupler. The user ran the
  app after the zoom and "Auto" speed changes too, and had them committed.
- Open to pull requests since 2026-11-30, with GitHub rules and settings to match (see the
  development notes).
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
  this file and commit messages). It is finished: the user dropped what was left (3 December), so
  don't list or propose it.
- In 0.12.0 the user tried, or asked to be taken as tried (3 December): opening a circuit
  file in its project, the installer, the LM358, LM393 and TLC555, the assistant's new program
  files, wiring, rewiring and warnings. They will report any problem. A 555 starting without a
  starting voltage, and same-named programs' undo, were tested later and are fine.
- Project folders may have subfolders (they hold what Windows or older projects put there).
- In 0.14.0, released, said by the user to look good but the parts not yet tested (they will
  over time): the first batch of new parts
  (electrolytic capacitor, 7812/7815/7905/7912/7915/LM337, named diodes and transistors, six
  connectors with "Plugged in") and a ±15 V supply example. See the roadmap for the limits.
- Also in 0.14.0, released, not yet confirmed working by the user: the 74HC595, MAX7219,
  ULN2003 and 74HC4051; an example counting on a 4-digit display through the MAX7219; "Add
  example" (was "Open example") and "Preferences" (was "Settings"); Cancel in place of "Not now"
  when saving an added example or import; and fewer time steps in circuits that store no energy.
- About 1070 tests pass (6 ignored); clippy and fmt clean.
  Rust 1.100 (edition 2024, MSRV 1.90), Windows 11.

## Building and releasing

```sh
cargo run --release -p dunbrec-app -- --example 12   # examples 1–38; shown once a project is open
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
- Features still to build are in one list, [docs/roadmap.md](docs/roadmap.md) (agreed 14 December; it replaced
  `ideas.md` and the parts wish list). Open items below are about the state of
  things, not features. A feature is added to the roadmap, not to another list.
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
- Nothing is reopened at startup: no project, no circuits (except after an update).
- The welcome tour is shown by itself once, to someone new. Settings from before it that list
  projects count as seen, and a user who has projects is never shown it unasked (6 December).
- Adua (`Products/Adua/app`) is the reference for how the interface looks. Item spacing stays
  egui's, and the palette keeps compact buttons (6 December).
- Work a crash left is offered when its project is opened, not at startup (3 December).
- Windows ties only project files to Dunbrec, not circuit files (3 December). So a circuit
  given with Open with that no project lists is left unopened if another project is opened:
  accepted.
- Add a person to `CONTRIBUTORS.md` only with their agreement.
- Updates are checked for only from Help > Check for updates, never at startup. Nothing is
  installed without the user's click. An installed copy has "Update now"; portable and
  development copies open the download page. What was open is reopened after an update only.
- The update window is laid out as Adua's is (title, close button, status line, actions in the
  window), not as a message box; Enter does nothing in it.
- The installer is all-users only; a per-user choice was turned down for now (7 December).
- Examples are chosen in a large window, categories on the left, not from a submenu.
- People mustn't have to hunt for parts: palette groups say what a part is, never what circuit it
  is for (examples may be grouped that way); each part is listed once, and other names and uses
  are search words.
- The parts list prints through the web browser, has one line per value, and lists sources and
  other simulation-only items apart. No CSV file unless asked.
- The menu bar shows on the Projects screen too, with only the project items, Preferences, Quit and
  Help live and the other headings greyed; add no buttons to that screen for what a menu does.
- Instruments never dock. Popped-out window positions are not remembered, on purpose.
- No close-all buttons on tab bars. No "New folder" or File > New submenu; program files are made
  from a chip's properties.
- Problems with a circuit's files are reported only once it is open.
- Dropping a part keeps the Place tool. Releasing Ctrl drops an unfinished wire.
- Build and Run save first.
- A new project gets a folder of its own unless the user unticks it.
- A circuit or source file new to a project asks to be saved into it at once ("Save" or
  "Cancel", which closes it and adds nothing), instead of waiting for a manual save. "Not now" was
  removed (5 December).
- Imported circuits are drawn with wires (up to 150 parts); KiCad's arrangement is not kept, and
  keeping it was turned down (3 December): don't propose it.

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
- Radio: the user only wanted the radio example, which is built, and is not much interested in
  radio circuits (3 December): don't propose more radio parts. FM broadcast frequencies are left
  out.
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
- The MAX7219 counter example runs at about 35 % of real speed (looked into 5 December, and left
  there): no one part of the work dominates, and skipping the matrix's empty entries was slower.

## Open items

1. **ngspice cross-check** (`ngspice_tests.rs`: every exportable example and a powered 7805):
   DC voltages and currents agree to 0.1 %, AC to 0.2 %, transients to 0.5 % RMS (`#[ignore]`d,
   about 40 s; also three examples with a changing source). Currents of chips
   (subcircuits) and AC from an antenna are not compared. A MOSFET imported from a netlist gets
   the size SPICE would give it, except in a Dunbrec export, where one left out means 1. The diode reads `NBV` as ngspice does;
   neither program uses `IBVL` and `NBVL`, and Dunbrec ignores the recombination current `ISR`
   and `NR` (nanoamps).
2. **Real Arduino firmware tests** (need `arduino-cli`; about a minute) cover `millis`,
   `analogWrite` on all three timers, `analogRead`, `Serial`, `attachInterrupt`, pin-change
   interrupts, timer 1's compare, overflow and capture interrupts, `tone`, `pulseIn` and
   `shiftOut`. `Wire` and `SPI` are unsupported.
3. **Assistant:** wires for added parts of up to 8 pins and rewiring of pins are built, and the
   user tried both (3 December). It is now given the logic analyser's channels; not yet tried in
   the app. Local models explaining circuits poorly is accepted (3 December): the guide says so,
   don't work on it.
4. **More chips:** the ATmega168 is built; the user tried it and it works (3 December). The
   ATtiny85 is put aside (5 December): don't propose it. Its plan stays in
   [docs/more-avr-chips.md](docs/more-avr-chips.md), decisions not agreed. Dunbrec up to 0.12.0
   opens an ATmega168 circuit as an ATmega328P.
5. **Not supported:** SPI, I²C, EEPROM, watchdog, serial receive; temperatures other than 27 °C,
   MOSFET above level 1, more than one logic family; KiCad hierarchical sheets, SPICE `.param`
   expressions, EXP/SFFM sources; saturating cores, SPICE `K` couplings that make no transformer
   Dunbrec has, and KiCad transformers with a split primary or two secondaries.
6. **Projects:** no multi-file C++ builds, build cache or search; a chip's program list shows
   only files its circuit already has.
7. **SPICE import skips `POLY` sources** with a warning, so another maker's op-amp model that
   holds them will not work. Supporting them is not planned or agreed.

## Offered, not agreed (ask first)

- New parts, connectors and controller boards: the roadmap.

- Ask to add a circuit file opened from outside the project (today it is not asked about).

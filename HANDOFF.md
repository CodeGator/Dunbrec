# Dunbrec — handoff

State of the project for whoever picks it up next. Developer notes are in
[docs/development.md](docs/development.md); this file covers status, decisions and open work.

[README.md](README.md) is only a **summary** with screenshots (the user's decision): features at a
high level, one line on what it is written in, no steps and no other technical detail. There is
**no user guide**, by the user's decision: the project is too young and changes too much to keep
one up to date.

*Last updated: end of 2026-11-28. Version 0.6.0 in progress: four LED displays, every chip's
program is now a visible source file, the assistant can add every part (drawing parts in series
with wires), Claude Code is a third assistant provider, and the assistant's answers are formatted
and easier to follow. Ctrl+S now works while typing, and source files stay inside the project
folder. Saving no longer writes over what another program put in a source file. Program files no
chip runs are greyed at the bottom of the project and open in tabs of their own (the user has not
reported trying this). Version 0.5.0 is released and published. Start at "0.6.0" below.*

## Status

All eleven planned phases are done and committed on `main` (one commit per phase, "Phase N: …"),
plus Phase 12 (integrated circuits) and a fix for probes failing after opening a document.
Version 0.3.0 was released on 2026-11-21 (tag `v0.3.0`, merged to `main`; 0.1.0 and 0.2.0 were
released the same day). Version 0.4.0 was merged to `main` and pushed to `release` on 2026-11-22;
the workflow drafts the GitHub release `v0.4.0`, which is published by hand. Version 0.5.0 was
merged to `main`, pushed to `release` and published on 2026-11-26. Work branches are named after
the application version and merged into `main`; this one is `0.6.0`, last pushed to `origin` on
2026-11-28, up to `9803e2b` (a push of a work branch starts no workflow). A release is cut by
merging the branch into `main` and pushing `main:release`, which drafts the GitHub release (see
`.github/workflows/release.yml`). Publishing
the draft is a separate step, done when the user asks (`gh release edit v<version> --draft=false
--latest`, after checking the assets and checksums). Then the next version's branch is made from
`main` with the version bumped.

| Phase | Content |
|---|---|
| 1–3 | Workspace, data model, netlister, `.dbr` format; linear DC (MNA); transient + scheduler |
| 4 | Diode/BJT/MOSFET models, Newton-Raphson, junction capacitances, ringing control |
| 5–6 | egui schematic editor; live simulation with oscilloscope and multimeter |
| 7–8 | SPICE/KiCad import, SPICE export; DC sweep, AC, Bode plotter, curve tracer, function generator |
| 9 | Parts library, examples, clipboard, settings, icon, MSI installer |
| 10 | Event-driven digital logic mixed with analog; logic analyser |
| 11 | ATmega328P emulation with `.hex` firmware; serial monitor; Arduino examples |
| 12 | Composite parts; 741 op-amp (Boyle macromodel); 555 timer; examples 12–14 |
| 13 | Dockable panels: every panel is an `egui_dock` tab; layout saved between sessions |
| 0.2.0 | Switches group: SPST, SPDT, DPST, DPDT (`ComponentKind::MultiSwitch`, `SwitchContacts` device) and hold-to-press push buttons (`Switch { momentary }`, `Canvas::push_buttons`) |
| 0.3.0 | Projects (a `.dbrproj` file listing circuits and firmware files), Junction and hops, J key, CD4066, Linear group |
| 0.4.0 | Settings dialog; Assistant (Ollama or Claude); pop-out instruments; text size; every confirmation a message box; Code panel tabs; project behaviour changes. See "0.4.0" below |
| 0.5.0 | Projects screen (nothing else shown without a project); assistant draws new circuits with real wires and can add sine sources; no circuit open until one is opened; a central area that never collapses; closable schematic tab. See "0.5.0" below |
| 0.6.0 (in progress) | LED, LED bar and 7-segment parts; a chip's program is always a source file; new circuits join the project when saved; the assistant adds every part, works through Claude Code too, and formats its answers. See "0.6.0" below |

Health at handoff: `cargo test --workspace` 600 passed, 0 failed (2
ignored: a real Recycle Bin check and an emulator speed benchmark); `cargo clippy --workspace --all-targets -- -D warnings`
and `cargo fmt --check` clean. Toolchain: Rust 1.99 (edition 2024, MSRV 1.90), Windows 11.

## Building and checking

```sh
cargo run --release -p dunbrec-app -- --example 12   # examples 1–15, see File → Open example
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
cargo test -p dunbrec-mcu --release speed -- --ignored --nocapture   # emulator speed (~139 MHz equiv.)
powershell -ExecutionPolicy Bypass -File tools\build-installer.ps1   # MSI; needs WiX (dotnet tool)
```

## Architecture in brief

| Crate | Role |
|---|---|
| `dunbrec-core` | Schematic, `ComponentKind`, pins/domains, units, models, netlister + diagnostics |
| `dunbrec-sim` | MNA solver, devices, DC/sweep/AC/transient; `digital.rs` (logic), `mcu.rs` (MCU glue) |
| `dunbrec-mcu` | Standalone ATmega328P emulator, Intel HEX, firmware loading, assembler, demo programs |
| `dunbrec-io` | `.dbr` (RON), SPICE import/export, KiCad import, auto layout |
| `dunbrec-instruments` | Scope/meter signal processing |
| `dunbrec-app` | eframe app; `live.rs` runs the transient on a worker thread. The 0.4.0 modules are listed under "0.4.0" below |

UI layout (`dock.rs`, `PaneViewer` in `app.rs`):

- The schematic, palette, properties, checks and values are `Pane` tabs in an
  `egui_dock::DockState`. The menu bar, run toolbar and status bar are fixed. `dock.rs` has the
  pane list, `default_layout`, `open` / `close` placement and `sanitize`; `PaneViewer` (in
  `app.rs`) draws each pane from borrowed app state.
- **Instruments never dock** (the user's decision): each is a floating window
  (`Bench::scope_window` / `meter_window` / `logic_window`, `Analyses::show`,
  `SerialMonitor::window`, `Debugger::window`), switched by the `show_*` flags. Since 0.4.0 each
  goes through `float::window`, which draws it as an `egui::Window` inside the main window or,
  after its "Pop out" button, as a real OS window (an immediate viewport) that can leave the main
  window (see "0.4.0"). They briefly were dock tabs in the
  first version of Phase 13. `Pane::Retired` (`#[serde(other)]`) lets layouts saved then still
  load; those tabs are dropped on load.
- In `egui_dock` splits, `fraction` is the share of the *first* child (left or top), which is
  the new panel for `split_left` despite the crate's wording. `dock.rs` has a test on the real
  proportions.
- The layout is saved under `dunbrec.layout.v1` in eframe storage, separate from `Settings`,
  and restored through `sanitize` (retired tabs dropped, duplicates removed; a layout with neither
  the schematic nor the empty central area `Pane::Workspace` means default). Bump the key suffix if panes change in a way old layouts cannot express.

Key mechanisms worth knowing before changing the engine:

- **The transient scheduler owns time** (`transient.rs`). It lands steps exactly on
  breakpoints, and cuts steps at watched threshold crossings. Digital inputs and MCU pins are
  just watches on analog nets.
- **Logic parts** (`digital.rs`) are event-driven. Outputs are Norton drivers with a ramp;
  inputs use VIH/VIL hysteresis.
- **Microcontrollers** (`mcu.rs`):
  - Each pin is an `McuPin` Norton device: 25 Ω output, 35 kΩ pull-up, 1 GΩ floating.
  - The chip runs ahead on a clone until its next event (pin change, ADC sample or horizon).
    The analog solver steps exactly there and the clone is adopted.
  - An input crossing before that point discards the clone, replays the committed chip to the
    crossing, then applies the input. Timing is cycle-exact.
  - Sync points that are not pin changes do not reset integration (`kink = false`).
- **Integrated circuits** (`macromodel.rs`):
  - A `MacroModel` is a small netlist, like a SPICE `.subckt`. A `Composite` device builds its
    elements as ordinary devices and presents them as one device, with internal nodes named
    `U1#<net>` (and `U1#<part>.<suffix>` for a part's own internal nodes). Device indices still
    match netlist elements.
  - The 741 is the PSpice-library Boyle macromodel. Its linear POLY sources are sums of plain
    controlled sources. `dunbrec_core::opamp_subckt` holds the SPICE original, which SPICE export
    writes out; keep the two in step. Adding an op-amp means adding its macromodel plus an entry
    in `OPAMP_PARTS` and `opamp_subckt`.
  - The 555 is mixed-signal. Its analog half (divider, output-high drop, supply current) is a
    composite. Its comparators, latch and switches are a digital part (`circuit.rs`,
    `timer555_logic`). Inputs are `InputSense` comparators (`V(p) − V(n)` against thresholds),
    and outputs are `SwitchDriver`s: resistive switches that ramp geometrically over 100 ns.
  - Tests in `ic_tests.rs` check data-sheet behaviour: gain, GBW, slew, swing, 555 timing.
- **Live edits** go through `Transient::update_element`. Returning `Ok(false)` means "restart
  needed", which is what an MCU firmware or clock change does.

## Decisions (agreed with the user)

- GUI egui/eframe; own Rust simulation engine. ngspice is a dev-time reference only and is
  never shipped.
- Publisher CodeGator; **GPL-3.0-only** licence (changed from MIT on 2026-11-21; earlier commits
  were published under MIT).
- Microcontrollers:
  - Own AVR emulator; simavr was rejected because it is GPL (that reason lapsed when the
    project became GPL-3.0; the in-house emulator stays).
  - ATmega328P first.
  - A chip's firmware field is a `.hex` path (relative to the `.dbr`, reloaded on every Run), a
    source file's path (`main.asm`, `fw/blink.ino`: the file beside the `.dbr`, built on Run),
    empty (no program), or the older `source:<name>` (text kept inside the schematic) and
    `builtin:<name>` (which the app replaces with a sketch on opening, see "0.6.0").
  - File format: `Schematic.sources` (a map of name to `{ language, text }`) was added with
    `#[serde(default)]`, so older `.dbr` files load unchanged and the version number was not
    bumped. An older Dunbrec opening a file that has sources ignores them.
- The user wants technical options explained in plain terms, with a recommendation, and
  confirmed before they become plans.
- **Readability.** The user has poor eyesight: every confirmation or question is the standard
  message box (`dialog.rs`, large type, one fixed width), never a small inline form. There is
  one text-size setting that scales the whole interface (`Settings.text_size`, applied with
  `set_zoom_factor`).
- **Destructive prompts default to the safe button.** In "Delete from disk" Cancel is
  highlighted, so a stray Enter cannot delete; in the unsaved-changes question Enter presses
  Save (when there is one) or Keep editing, and Escape keeps editing.
- **One unsaved-changes question** everywhere (`dialog::unsaved_changes`): "<name> has unsaved
  changes. Keep editing or discard those changes?" with Save / Discard changes / Keep editing, or
  only the last two where saving first makes no sense (deleting the file).
- **No project is reopened at startup**, so an open project is never a surprise (the old
  `Settings.project` is gone; old settings files still load). A project given on the command
  line still opens.
- **Source files stay inside the project folder** (strict, agreed 2026-11-28; the user preferred
  it to asking each time). A chip's source file is read and written only there, so a circuit
  saved outside the project cannot use one. Paths to other computers or devices named in a file
  are not followed unless inside it, and nothing outside it is deleted. A local `.hex` elsewhere
  is still read, and a listed file elsewhere may still be renamed. The rule is in `fence.rs`;
  keep to it: judge a path as written before touching the disk, pass the project folder to
  anything that reads or writes a path named in a file (`Project::root`, `OpenCircuit::set_root`;
  empty means nothing is inside), and give the simulator only a netlist that has been through
  `fence::confine`. `dbr::from_str` does not take file-named sources from a circuit file.
- Window positions of popped-out instruments are deliberately **not** remembered: a window that
  always reopens at the default place is the escape hatch if one is ever lost. Only the choice of
  "popped out" is kept. Instruments > Dock all instruments is the other way back.
- Don't search the user's personal folders (Desktop, Documents, OneDrive) for files without
  asking; stay in the repo, `projects/` or the scratchpad.
- Don't drive the user's mouse or keyboard for UI testing without asking. Window screenshots
  are fine.

## Open items

1. **ngspice golden cross-check** (from phase 4).
   - Needs ngspice installed.
   - Plan: store reference results for fixture circuits and compare within tolerance: about
     0.1 % for DC, bounded RMS error for transients.
2. **Real Arduino firmware tests.** Done for blink, `analogWrite`, `analogRead`, `Serial.print`
   and `millis` (see `mcu_tests.rs`, "Real Arduino sketches"). They need `arduino-cli` with the
   `arduino:avr` core and skip without it. Not covered: timer interrupts through `attachInterrupt`
   and `Timer1`-style libraries, `tone()`, `pulseIn`, `shiftOut`.
3. **UI verification of phase 11 in the running app:** done. The readme screenshots show an
   Arduino sketch running with the serial monitor.
4. **Assistant.** Not yet done: parts with more than two pins are added on labels only, with no
   real wires (a new circuit of small parts is still drawn tidily, and parts in series are drawn
   with wires); rewiring (moving a pin to another net) is not a suggestion; it cannot create a
   program file for a chip, only replace one the circuit has; the logic analyser's data is not in
   its context. The prompt may need more tuning: it has had a day's use with Ollama and Claude
   Code, mostly on one request and one question, and small local models are weak at explaining
   or diagnosing circuits. None of its screens was checked by anything but the user looking at
   them, a screenshot of the formatted answers, and tests of the logic underneath.
5. **More chips.**
   - Op-amps such as the LM358 and TL072, and a comparator such as the LM393, would reuse the
     composite machinery.
   - A CMOS 555 (TLC555) would need different output levels.
   - The ngspice cross-check (item 1) can now also cover the exported 741 subcircuit.
6. **MCU firmware development** (debugger, assembly text, Arduino C++ builds): phases A and B
   and C (Arduino C++ via arduino-cli) built; D (more chips) is not. See
   [docs/mcu-firmware-development.md](docs/mcu-firmware-development.md).
7. **Not yet supported:**
   - MCU: SPI, I²C, EEPROM, watchdog, serial receive and other chips.
   - Simulation: a fixed temperature of 27 °C, MOSFET level 1 only, and a single logic family.
   - Import: KiCad hierarchical sheets, SPICE `.param` expressions and EXP/SFFM sources.
8. **Projects** (built in 0.3.0; changed in 0.4.0 and 0.5.0, and where those sections differ
   from this item they are right: for one, there is no "New folder", and circuits do not share
   source files). A project is a *file*,
   `<name>.dbrproj` (JSON, `project::EXTENSION`), listing the project's files relative to its
   own folder (`files`) and any folders to show while empty (`folders`); `version` 1. The
   `.dbr` circuits and the `.asm`/`.ino` sources are ordinary files, and the project view shows
   only what the file lists, so other files in the same folder stay out of it. (The first design
   was a plain folder; the user preferred a file, because the system folder dialog cannot pick a
   folder that does not exist yet and a file lets other files share the folder.)
   - `project.rs` (no UI, tested against a scratch folder): `Project` (`create` writes the
     project file and `Circuit 1.dbr` beside it, or the next free name; `open`, `save`, `reload`,
     `add_files`, `add_folder`, `remove` (list only), `moved`, `refresh` which builds the `Entry`
     tree and marks listed-but-missing files), `rename` (renames on disk, updates the list, then
     rewrites the firmware references in every other listed `.dbr` with `rewrite_refs`; the open
     schematic is updated in memory by the app), `delete` (disk and list), and the source
     plumbing below.
   - **Source files.** A source whose name ends in `.asm`, `.s`, `.ino` or `.cpp`
     (`dunbrec_core::source_language_of`) is a *file*: its key in `Schematic.sources` is its path
     relative to the schematic's folder, with `/`, and a microcontroller's firmware field holds
     the same string. `hydrate` reads the files a schematic refers to when it opens;
     `for_saving` leaves them out of the `.dbr`; `write_sources` writes them on Save (only if the
     text differs; the app then lists new ones in the project); outside edits are taken up as
     in "Saving beside other programs" under "0.6.0". All of them only inside the project folder
     (see Decisions). Sources named without such an extension are the older embedded kind
     (`source:<name>`), still supported; `extract_embedded` moves them into files (the panel's
     *Move to files* button).
   - `dunbrec_sim::load_firmware` accepts `source:<name>`, a path of a source file (from
     `sources` if open, else read from disk beside the schematic) and `.hex`/`builtin:` as before.
   - `project_ui.rs` is the panel (`Pane::Project`, a tab beside the palette): tree and context
     menus on the name, folders, files and empty space. It returns a `Command` that
     `DunbrecApp::run_project_command` carries out; the questions it needs (a name for a new file,
     folder or circuit, a new name, confirming a delete) are message boxes, not inline forms
     (`NamePrompt` in `project_ui.rs`, `DeleteAsk` in `app.rs`). File → New project (Save dialog) /
     Open project / Open recent project / Close project. `dunbrec.exe <file>.dbrproj` opens a
     project, and the installer associates `.dbrproj`. Every change to the project is written to
     the project file at once (there is no project "Save").
     Focus returning to the window re-reads the file and the sources (`refresh_project`).
   - **Not done yet:** multi-file C++ builds (a sketch folder with several `.cpp`/`.h`; the
     Arduino build still takes one file's text) and a per-project build cache with the `.hex`
     output in an ignorable subfolder; a source file shared by two open schematics is
     read separately by each; the firmware picker lists only sources already open in the
     schematic (open a file from the Project panel to add it); no "reveal in Explorer"; no
     project-wide search; the installer's `.dbrproj` association is built but not installed or
     tried.

9. **Assistant: describe the flow of a circuit** (asked for by the user on 2026-11-28; met
   with Claude Code, not with Ollama; ask whether anything more is wanted).
   - Claude Code `sonnet` answered correctly on the "555 LED blinker" example (about 8 s). The
     user then found its "DIS transistor" confusing and the panel hard to read, both since
     addressed ("Answers that can be followed" below).
   - `qwen3:8b` was badly wrong four times out of four (`Describe the flow of this circuit.`, no
     live readings, 40 to 60 s each): the wrong timing capacitor or charging path, "monostable",
     and once invented faults with advice that would break the circuit. A right answer: C2
     charges through R1 and R2 to 6 V, discharges through R2 alone into DIS to 3 V, about 1 Hz;
     OUT drives the logic LED directly; C1 only steadies CTRL.
   - Suggested for local models, not agreed: test whether better facts help, before changing the
     app. Add to the circuit text each net with everything on it, and what each chip pin does
     (now it is a parts list, so the model has to trace the nets itself). A larger local model
     was the other option.

## 0.4.0

New modules in `crates/dunbrec-app/src`:

| Module | Role |
|---|---|
| `settings_ui.rs` | File > Settings dialog, one page per category (Appearance: theme and text size; Assistant: provider, models, context size, Claude key, and for Claude Code a sign-in test). Choices apply at once |
| `ai.rs` | Providers: Ollama (`/api/chat`, `/api/tags`), Claude (`/v1/messages`, `/v1/models`) and, since 0.6.0, Claude Code (`ai/claude_code.rs`). Requests are built and replies parsed by plain functions (tested without a network); the HTTP runs on a worker thread (`ureq`) and streams `Event`s back. `AiSettings` is in `Settings`; the **Claude API key lives in the Windows Credential Manager** (`keyring`, entry `Dunbrec` / `claude-api-key`), never in the settings file |
| `assistant.rs` | The Assistant panel (`Pane::Assistant`, a tab beside Properties): chat, Enter sends (Shift+Enter newline), replies stream in. Builds the system prompt (instructions, the circuit as SPICE, Checks, firmware, live readings) fresh for each question. Draws suggested changes as cards |
| `edits.rs` | Suggested changes and applying them: `Edit::{Set, File, Add, Remove}`. `dunbrec-set` blocks (`R2 = 1k`, `RV1.wiper = 0.5`, `SW1 = closed`), `dunbrec-file NAME` blocks (whole new file, shown as a diff) |
| `part_edits.rs` | `dunbrec-add` (`R5 resistor 10k VOUT 0`: designator, kind, value, then a net per pin in pin order; `0` is ground) and `dunbrec-remove` blocks. The `KINDS` table drives parsing, the pin-order help given to the model, and a test, so they cannot disagree |
| `float.rs` | `float::window`: an instrument as an inline window or, popped out, a real OS window. `dock_all`, `any_popped`; the popped state is egui persisted data keyed `("popped", title)` |
| `dialog.rs` | Message boxes, and `unsaved_changes` (see Decisions) |

How the assistant works (the rules worth keeping):

- **It only talks, plus cards.** Nothing changes until the user presses Apply on a card. Apply is
  one undo step and all-or-nothing; an edit that cannot be made leaves the document untouched.
  Apply is disabled while the answer is still streaming.
- **Context per question:** SPICE export (or a parts list when the circuit has digital parts or
  errors), Checks, firmware sources (each capped), live readings (running simulation snapshot or
  DC point, ignored if older than the last edit; serial tail; oscilloscope channels from the
  captured sweep; multimeter; the paused MCU's registers when the debugger window is open and not
  stale). Readings are built lazily on send (`assistant_readings`, `instrument_sections` in
  `app.rs`).
- **Adding parts** (`part_edits.rs`): a two-pin part between existing nets is *drawn beside them
  with real right-angle wires*: candidate positions and rotations near the closest points on each
  net (pins, wire ends, points along wires, the existing ground symbol) are scored by wire length
  and crossings, rejected if they run through parts or along wires, then the best few are checked
  electrically. Anything else is laid out below the drawing with stubs and net labels
  (`dunbrec_io::layout`); a net the circuit never named first gets a label on one of its pins.
  **Every addition is verified** against the netlist (each new pin on the requested net; no
  existing net joined or split) or nothing changes. Removal deletes the part and the stubs or
  ground drawn for it; wires the user drew stay.
- **Parts it can add:** every one in the palette since 0.6.0 (see "0.6.0"); a test fails if a
  new palette part has no kind word.

Other 0.4.0 behaviour:

- **Code panel.** One tab per source file of the open circuit (`CodeEditor::tabs`), each with its
  own text and scroll state (ids keyed by file name). "＋ New…" on a saved circuit creates the
  file **on disk at once** (like the Project panel) and lists it in the project if the circuit is
  in it; an Untitled circuit keeps it in memory until first save. The panel says where the file
  is, or that it is not on disk yet.
- **Projects.** Closing a project, or switching to another, also closes the open circuit if the
  project lists it (and with it its source tabs), asking the unsaved-changes question first;
  a circuit the project does not list stays open (`circuit_belongs_to`, `leaves_circuit`).
  Deleting the open circuit's file asks about unsaved changes, then the delete, then closes it
  (blank Untitled circuit).
- **There is always a document.** *Superseded in 0.5.0: see "0.5.0". A `Document` still always
  exists in memory, but `circuit_open` says whether it is shown.*

## 0.5.0

Built on the `0.5.0` branch. What it adds, and the decisions behind it (all agreed with the user).
The paragraphs run oldest first: "Several circuits" and what follows it supersede the single
schematic tab, the Code panel and the New submenu described earlier.

**Assistant builds circuits properly.**

- `dunbrec-io/src/tidy.rs`: a new circuit made only of new nets is drawn like a schematic, not on
  labels: supply rails along the top (nets a voltage source's + pin is on, or named VCC/VDD/...),
  a ground symbol on each ground pin, parts in three rows (rail side, middle, ground side) in
  columns that follow the signal (BFS from an input net). A transistor gets the part on its
  collector above and on its emitter below; a resistor to the rail and one to ground that share
  a net form one column (a divider). Wires come from an orthogonal router (Dijkstra over grid
  cells, bend and crossing costs; never through a body; crosses another net only straight across
  a plain wire, since crossing wires do not connect and an end on a wire does). Every net gets a
  label so it keeps its name (`verify` looks nets up by name).
- `part_edits::place_tidy` tries it on a copy and runs the same `verify` as everything else; on
  any failure it falls back to the old label layout (`place_with_labels`). It is only used when
  every new net is new or ground; parts added to existing nets still use `try_wire` or labels.
- New part kind **`vsine`** (value `amplitude@frequency`, e.g. `10m@1k`; sine, no offset) and
  aliases for kind words models tend to use (`voltage`, `battery`, `ac`, `cap`, ...). The prompt now
  tells the model never to claim it changed anything, to list every pin's net, to add new parts
  (including sources) with `dunbrec-add` only, and shows a full common-emitter stage as an example.

**Projects screen** (`projects_screen.rs`). With no project open it is the whole window (no menu,
toolbar, panels or instrument windows): New project, Open project, Recent projects (open, Rename,
Show folder, remove, Clear list) with search, sort (recent, name, folder), a filter (all /
available / file missing) and paging (10 per page; `RECENT_PROJECT_LIMIT` is 50), Settings, Quit.
A circuit file given on the command line waits there with an offer to make a project for it
(`waiting_circuit`; `Project::create_for` lists it where it is, nothing is copied). A project's whole box opens it (`recent_row` senses the box before its buttons). Renaming
changes only the project file (`project::rename_file`); `Settings::rename_project` keeps the list.
Closing a project closes its circuit (`close_circuit`). File > New is a submenu (circuit, assembly
file, sketch, folder) that creates in the project, and the Project panel's right-click menus have
the same New submenu. The File menu keeps only Close project for projects. The close icon is a
plain "x" (U+00D7): the dingbat "x" had no glyph in egui's fonts.

**No circuit until one is opened.** `circuit_open` is true only after a circuit is opened, made or
imported (`replace`), false after `close_circuit`. Opening or making a project opens no circuit.
While it is false, Save, Export, Edit, Simulate, Instruments, the run toolbar and all shortcuts
except Ctrl+N and Ctrl+O are disabled, and the title shows the project name.

**Central area that never collapses.** egui_dock deletes an area when its last tab goes, and its
neighbours spread into the space. `Pane::Workspace` is an uncloseable, invisible tab (styled in
`tab_style_override`) that holds the central area while no circuit is open;
`dock::sync_documents(dock, circuit_open)` (called from `dock_area`) swaps it with the schematic
and closes the Code tab (its files belong to the circuit). `Pane::floats()` keeps the schematic and
workspace from being dragged into windows. The schematic tab has a close button; middle-click and
the tab's right-click Close come through `TabViewer::on_close`, which asks to close the circuit
(`Pending::CloseCircuit`, with the unsaved-changes question). File > Close circuit, Ctrl+W.

**Demo programs are files** (`dunbrec-mcu/demos/*.asm` and `*.ino`, listed in `demos.rs`).
Choosing one in a chip's properties (`Properties::demo`, then `DunbrecApp::use_demo` and
`OpenCircuit::add_demo`) writes a new file beside the circuit with `project::new_source_copy`
(never overwrites), points the chip at it, lists it in the project, opens the Code panel and, for
a sketch, starts a build. Keep a demo's two sources and its compiled-in program behaving alike
(tests in `demos.rs`).

**Scrolling the schematic.** The wheel scrolls (Shift: sideways, which egui does itself), Ctrl or
a pinch zooms, middle-drag and the two scroll bars move the view (`Canvas::scroll_bars`; the bars
cover `scroll_extent`: the drawing plus half a screen, and what is in view).

**Build and Run save first** (`save_before_build`, the user's choice): `run_pressed` for every
run the user asks for, `build_pressed` for the Build button. The app's own restarts
(`sync_live`) and the build a new demo starts save nothing.

**Run builds sketches first.** `start_sim_with` finds unbuilt ones (`unbuilt_sketches`,
`dunbrec_sim::unbuilt_sketch`) and sets `run_after_build`; `continue_run` builds them one by one
through the circuit's `CodeEditor`, then starts, or shows the failing file and a message.

**Speed "Auto"** (`Bench::run_speed`) is real time for a circuit with a microcontroller while the
oscilloscope and logic analyser are closed, otherwise four scope screens per second (which made
the demos look dead: blink changed every 12 s). `sync_speed` tells a running simulation.

**Several circuits, two rows of tabs** (design and decisions:
[docs/multi-document-editor.md](docs/multi-document-editor.md)).

- *Top row:* each open circuit is `Pane::Circuit(id)` in the central area, which the invisible
  `Pane::Workspace` tab marks permanently. `dock::sync_documents` keeps the tabs matching the open
  circuits and puts a dragged-away one back; the app passes `AllowedSplits::None` while a circuit
  tab is being dragged. `Pane::Schematic` is now an alias of `Workspace` (old layouts), and the
  Code panel is gone.
- *Second row:* each `OpenCircuit` has a `DockState<DocTab>` (schematic and source files), drawn by
  a nested `DockArea` (`DocViewer` in `app.rs`). `hidden` holds closed file tabs. `code_ui.rs`
  draws one file (`CodeEditor::show_file`); builds are polled every frame.
- *Active circuit:* `circuits` is never empty (a blank, unshown one when none is open, with
  `circuit_open` false), so code that reads "the document" always has one. `switch_to` stops the
  simulation, swaps the instruments, debugger, serial monitor and assistant (`Tools`) between the
  app and the circuits, keeps which windows are shown and the speed, and carries the clipboard.
  `add_circuit` and `close_circuit_at` are the only ways circuits come and go.
- *Unsaved changes:* `at_risk(&Pending)` lists them; one gets `dialog::unsaved_changes`, several
  `dialog::unsaved_list`.
- *No shared source files:* `shared_sources` is checked when a circuit is opened (offering copies,
  `open_with_copies`) and when it is saved elsewhere. It only knows about *open* circuits. The
  assistant's new-file suggestions are not checked.
- *Project panel (stage 3):* `project::code_of` says what a circuit's chips run (`CircuitCode`);
  `Project::refresh` reads it from every listed circuit file, and `DunbrecApp::project_code`
  overrides the open ones with their live state. The panel shows each circuit's files under it and
  unused ones greyed at the bottom (see "Program files no chip runs" under "0.6.0"). Each frame `check_new_code` notices files a chip has come to use
  (opens them; asks if another circuit uses them) and `list_used_files` adds them to the project.
  `ask_assign` / `assign` give an unused file to a chip, moving any unsaved text with it.
- *No close-all buttons* on the outer dock's tab bars (the user found them confusing: they closed
  a whole group). Each tab keeps its own close button; the collapse triangle stays.
- *Menu bar and toolbar* are enlarged by `Settings::bar_size` (Small/Medium/Large, Medium by
  default; the user could hardly see them). The menus need the factor twice, on the bar and in
  their `MenuConfig`. The toolbar wraps in a narrow window.
- *Source colouring:* `code_ui::tokenize` (assembly) and `cpp_tokens::tokenize` (sketches,
  basic by the user's choice: word lists, no parsing, no library); one palette, numbers orange.
- *Placing* (the user's decision): dropping a part leaves `Tool::Place` for that part, never
  Wire; the newest part, dropped or clicked, is selected.
- *Label tool pointer:* `canvas::label_cursor`, a tag (the user's choice, to tell it from Wire).
- *Held keys* (`Canvas::hold_tool`): Ctrl lends Wire, Alt lends Select. The user chose that
  letting go of Ctrl drops an unfinished wire. A lent tool never switches itself to another.
- *Dragging* takes along only what was joined when the drag began (`Joined`); passing over a
  wire end connects nothing. Letting go with a pin on a wire still connects, by position.
- *Opening* a circuit centres its drawing at 100% (`Canvas::centre_drawing`), once.
- *Status bar* (the user could not read the old one): only `tool_hint` for a tool other than
  Select, and the zoom; nothing with no circuit. Mouse gestures are listed in Help > Keyboard
  shortcuts (`SHORTCUTS`).
- *Menus:* circuits, files and folders share `project_ui::item_menu` (Open, Rename, Remove from
  project, Delete from disk). Under a circuit are only its source files (the user's decision: a
  chip without one is not worth showing). New files are made from the chip's properties
  (`new_source_for`); there is no "New folder" or File > New submenu.
- *Removing and deleting:* `project::removal` says which source files go with a circuit (those no
  other circuit uses). Deleting uses the `trash` crate (Recycle Bin; tests remove for real instead,
  see `discard`). Either way the chips that ran a file that goes are cleared
  (`project::forget_sources`, `forget_in_circuits`): an undoable edit in an open circuit, written
  straight to a closed circuit's file, as renaming does. `DeleteAsk` is the question for both.
- *Nothing is reported about unopened circuits* (the user's decision): the red "lost file" and
  amber "shared" marks show only for open circuits (`project_ui::View::open`), and with none open
  Properties, Checks and Values say "No circuit open" instead of describing the blank placeholder.
- *Moving between circuits (stage 5):* Ctrl+Tab is taken from the raw input
  (`raw_input_hook`, so egui neither moves focus nor types a tab) and applied by `shortcuts`
  unless a question is up. `window_menu`; `Pending::CloseAll` / `CloseOthers`.
- *Not wanted* (the user, 2026-11-26): reopening the last project or its circuits.
- *Not done:* the assistant's new-file suggestions can still write over a file of the same
  name.

## 0.6.0 (in progress)

**Where things stand (end of 2026-11-28).** The commits on `0.6.0` after `9803e2b` (saving
while typing, source files inside the project folder, saving beside other programs, program
files no chip runs) are not pushed.

- *Tried by the user, who is happy with them:* the single LED, the source-file changes below, the
  bar display, the one- and four-digit 7-segment displays and the faster LED calculation. The LED
  display work is finished: the user decided to skip the 14 or 16 segment display.
- *Also tried:* adding a resistor and LED from a spare chip pin, which worked twice running after
  the fixes in "What the user's tries turned up" (with `qwen3:8b`); the bolder look of a lit LED
  ("that's fine"); Claude Code as the provider; saving while typing; the project-folder rule
  ("works good"); and saving beside other programs ("looks good"; see its section about the
  first try).
- *Committed without the user reporting on them:* the clearer wording, arrows and formatting of
  answers, the new conversation on changing model, and program files no chip runs. The bar
  display's bolder look has not been looked at either.

**Start here next time:** if offered, hear how "Program files no chip runs" went (the steps:
give a chip a new sketch, save, close the circuit; open the greyed old one, edit, save, close
with unsaved typing; then give it to a chip with unsaved typing), and how the formatted answers
and the change of model went. Also not yet tried: several chains on neighbouring pins
(for instance D8 to D10). A seconds counter project made for the user is in their Dunbrec
folder (`Display speed test`). Releasing 0.6.0 has not been asked for.

**Program files no chip runs** (2026-11-28; asked for by the user, who found the "Not used"
heading pointless; committed before the user reported trying it).

- Agreed: no heading; such files greyed (but readable) at the bottom of the project; they stay
  editable without a chip; double-click opens one in a top-row tab of its own; "Give to a chip…"
  is in its menu.
- Such a tab is an `OpenCircuit` with `program` set (`OpenCircuit::program`): an otherwise empty
  schematic holding the one source, the document's path being the file itself. So tabs, undo, the
  unsaved question and the outside-change protection are the circuits' own. `code()` is `None` for
  it. **`save_to` returns before writing a circuit file**: keep that branch ahead of
  `dbr::save`, or the program file would be overwritten with a circuit.
- With one in front, the circuit's menus, toolbar, panels, instruments and shortcuts are off
  (`program_in_front` / `circuit_in_front`).
- Never open twice: double-clicking goes to a circuit's tab that has the file; a circuit that
  comes to hold it takes it over with unsaved text (`assign`, `gather_programs`).
- Not renamed to a name that is no program's while it has unsaved changes.
- Not fixed, seen while building: source text boxes get their egui id from the file name alone
  (`CodeEditor::editor`), so two open files of the same name in different folders probably share
  a cursor and the box's own undo. Not tried.

**Offered, not agreed** (ask before building any):

- On the assistant's card, warn before Apply when new parts join nothing in the circuit but
  ground (a warning only). Offered twice, not answered.
- Warn on the schematic when a chip pin carries too much current (above 20 mA; 40 mA is the
  ATmega328P's absolute maximum). Only LEDs are warned about now.
- Fan several chains on neighbouring chip pins out to evenly spaced rows.
- Draw displays and other large parts added by the assistant with wires too.
- Let the assistant create a chip's program file, fixing at the same time its overwriting a file of
  the same name.
- Repair the two older hints with runs of spaces (noted under "LED displays").

**Claude Code as a provider** (asked for and agreed 2026-11-28; built on `0.6.0` because the
user did not want a separate branch). `ai/claude_code.rs` runs the installed `claude` once per
question; Settings > Assistant has it as a third choice (`sonnet` by default, `opus`, `haiku`),
and *Test connection* runs `claude auth status`.

- *Terms: decided.* On 2026-11-28 the user, as publisher, judged that Dunbrec meets Claude
  Code's terms; do not hold the release for this or raise it again unasked. (Raised first: two
  points on code.claude.com/docs/en/legal-and-compliance we could not settle, plan sign-in in a
  third-party product and the setting's name "Claude Code".) Changes must keep to the
  conditions: an unmodified Claude Code, each user's own sign-in and billing, no Claude.ai
  sign-in or credentials handled by Dunbrec, no sign-in method blocked (so never `--bare`, which
  refuses plan sign-in), and no use of Anthropic's names or logos as Dunbrec's own.
- *Talk only:* `--safe-mode --tools "" --strict-mcp-config --disable-slash-commands
  --no-session-persistence`, in a new empty temporary folder, instructions by
  `--system-prompt-file`, the conversation on standard input as one text.
- *`@` paths:* Claude Code reads and sends a file named after an `@` in the typed text even with
  no tools (confirmed by trying it; not so in the system prompt file). Every `@` sent is followed
  by a zero-width space, removed again from replies. Keep this if the input changes.
- *It adds its own context* to each request, even in safe mode: the account's email address,
  Windows version, working folder and date. Settings says so.
- A `result` line with `is_error` is a failure although its `subtype` says `success`.
- On Windows the npm install's `claude.exe` is run directly, not `claude.cmd`.
- A Dunbrec started from inside a Claude Code session passes that session's `CLAUDE*` variables
  on to it: clear them when starting the app for a test.
- Tried end to end by a temporary test (not kept): sign-in status, a reply, the `@` block, Stop,
  a wrong model name, and the 555 description. The user has since switched to it and used it.

**Answers that can be followed** (2026-11-28, after the user asked Claude Code for a circuit's
flow; all three agreed).

- The instructions now say to describe a circuit by what the schematic shows, to say that a
  chip's hidden parts are inside it (not "the DIS transistor"), and to keep automatic net names
  such as `N001` out of explanations. Tried four times with Claude Code `sonnet`, not with
  Ollama.
- Arrows showed as boxes: `fonts.rs` adds egui's `Hack` as a fallback for ordinary text and
  replaces the few signs no font has (`fonts::showable`, used for assistant text only).
- Assistant replies are drawn as Markdown (`markdown.rs`, parser `pulldown-cmark`): headings,
  bold (a brighter colour; there is no bold face), italic, lists, wrapping tables, code. The
  user's own messages stay as typed. Checked by a screenshot from a temporary test window.

**Another model, a new conversation** (2026-11-28, the user's view; agreed without a
confirmation question). Closing Settings with a different provider or model clears every open
circuit's conversation, stops an answer still arriving, and the panel says "New conversation
with ...". Nothing is cleared while Settings is open, or for other settings
(`DunbrecApp::follow_model`, `Assistant::follow`). Not yet tried by the user.

**Saving beside other programs** (2026-11-28; asked for by the user, who has tried it and is
happy with it). Saving used to write over what another editor had put in a source file.

- Each open circuit remembers what every source file held when Dunbrec last read or wrote it
  (`OpenCircuit::seen`, by path; not part of undo; follows renames and a file moved to another
  circuit). `note_files` runs every frame and reads only files new to the circuit.
- A file changed only elsewhere is taken up (`take_outside_changes`, on regaining focus and
  before a save), also in a circuit with unsaved changes. `Document::take_from_disk` puts the
  new text into the undo states that held the old, so undoing something else cannot revert it.
- A file changed both there and here is asked about on saving (`overwrite_dialog`: Keep mine /
  Use the other / Cancel, Cancel highlighted; "Use the other" is one undo step). A file that is
  no longer text offers only Keep mine / Cancel. `save_to` returns false while asking; a close
  or quit waiting behind it goes on after the answer, a Run or Build has to be pressed again.
- Known and accepted: undoing one's own typing back past an outside change, then saving, writes
  that older text.
- `project::sync_from_disk` is gone.
- *Unexplained:* on the user's first try no question appeared and the file ended up with
  Dunbrec's text; whether Notepad's change had been saved to it is not known. A temporary test
  of the same steps asked, and so did the user's clean second try. If it is reported again,
  record the file's changes while the steps are repeated.

**Saving while typing** (2026-11-28; tried by the user, who is happy with it).

- Ctrl+S and Ctrl+Shift+S were ignored while the cursor was in a text box; they now work there
  (`DunbrecApp::shortcuts`), unless a question is up. The other shortcuts still go to the text.
- An edit carried on past a save must count as unsaved: go on with `Document::continue_edit`,
  not `schematic_mut` (typing in a source file, drags, property sliders, the function
  generator). `schematic_mut` is for changes that are not edits (a switch being worked).
- Test such things with real key and mouse events: a test that calls `save_circuit` while the
  cursor is in a file does something the user cannot.

**The assistant adds every part** (asked for by the user).

- New kind words in `part_edits::KINDS`: `vpulse` (`low:high@frequency`), the controlled sources,
  `spdt` / `dpst` / `dpdt`, `button`, `cd4066`, `led`, `ledbar`, `7seg-cathode` / `-anode`,
  `4digit-cathode` / `-anode` and `atmega328p` (value `none` or a source file the circuit has).
  A zener is `diode zener`.
- A part with more than `layout::MANY_PINS` (8) pins may name only the pins it uses (`COM=0`);
  the rest are `layout::UNJOINED` (`-`), and `verify` checks they stayed unjoined.
- `U1.D13` as a net means that pin's net, for a part already there (`net_of_pin`) or one in the
  same block (`join_new_pins`).
- Drawing: large parts get their own room in `layout`, their stubs lead away from the side the
  pin is on (`pin_direction`), pasted parts clear the drawing above, and `tidy` leaves them to
  the labelled layout.
- A circuit with LEDs, displays or anything SPICE cannot hold is described to the model by
  `assistant::parts_list` (designator, kind, value, `PIN=NET`), not SPICE, whose names differ.
- The prompt's use so far is described in open item 4.

**Parts in series are drawn with wires** (the user's complaint: a part that is only electrically
connected, by labels, is not worth using; treat that as the bar for assistant drawing).

- `part_edits::chains` finds new two-pin parts in series that start at a net the circuit has and
  end at ground, at another of its nets, or at a net other new parts join (which gets a label).
  `draw_chain` searches straight runs from a pin on the start net, with an optional step to one
  side, and takes the cheapest that is clear and passes `verify`. It runs after `try_wire` and
  before the tidy and labelled layouts. About 65 ms on a 22-part circuit in a release build, so
  the assistant's card keeps the result (`tried_add`) instead of redoing it every frame.
- *Still on labels:* displays, chips and other large or three-pin parts, and any chain that finds
  no room. Several chains on neighbouring chip pins are wired but look busy; a fan to evenly
  spaced rows would be neater (not built).
- `verify` now also refuses a drawing that grounds a net of the circuit when nothing in it was
  grounded before (it used to pass). The label fallback puts a name on the pin itself where a
  stub would run into something.
- A net made only of new wires has no label, so `verify` finds it by its pins.

**What the user's tries turned up** (2026-11-28; each fix agreed). All were silent failures:
treat a suggestion that reports success but does not do what was asked as the worst kind.

- *Ways a model writes a chip's pin* (`part_edits::name_chips`, `PIN_MARKS`): `U1.D9`,
  `U1:D9`, `U1_D9`, `U1-D9` and plain `D9` all mean the pin, unless the circuit has a net of that
  name. A plain pin name with two chips is refused. Before this, each unknown spelling made a new
  net that looked joined and was not.
- *Made-up automatic names* (`assistant::unshown_nets`, `part_edits::set_apart`): a parts list
  leaves out the nets of unconnected pins, so a model inventing `N001` was wired to D0. Such a
  name is now a new net. The parts list also names a chip's unconnected pins, and the prompt says
  to use exactly the pin the user names.
- *Empty answers:* a reasoning model can fill its context and say nothing, which looked like
  nothing happening. Ollama's `done_reason: "length"` is now reported, as is any empty answer
  (not one the user stopped), and the wait shows "Thinking…".
- *Models*, the same one-resistor-one-LED request eight times each, right and wired:
  `qwen3.5:4b` 3 at 8K context (one ran out of room) and 7 at 16K (probably luck), `qwen3:8b`
  7 at 8K. `qwen3:8b` was recommended and the user switched to it. Turning reasoning off made
  `qwen3.5:4b` much faster and mostly wrong. Dunbrec's context size overrides Ollama's own
  setting. To repeat such a test, write `build_system_prompt`'s text to a file from a temporary
  test, post it to `/api/chat`, and pass each reply through `add_parts` (no script is kept).
- *A lit LED looked faint* beside a logic LED. A single LED and a bar's are painted with
  `leds::bold` (1.5 times the brightness, at most 1), and a single LED has a solid centre. The
  7-segment displays are as they were.

**What a chip runs is always a file the user can see** (the user found it confusing that a demo
ran with no source file; the table of changes was agreed).

- A new chip has no program.
- A circuit opened with `builtin:` chips (the examples, older circuits) gets their sketches as its
  own sources (`OpenCircuit::give_builtins_files`, called from `add_circuit` and at startup), kept
  in memory until saved. An older circuit then counts as unsaved; an untouched example does not.
- `builtin:` still loads, and the example schematics still use it, so simulation tests need no
  toolchain. Running an Arduino example in the app now needs `arduino-cli` (accepted by the user).
- Source files that exist only in memory (`OpenCircuit::unwritten`) take a free name when saved
  (`avoid_files_in`: `blink2.ino`), never writing over or sharing a file. So do files copied by
  Save As to a folder where a different file has the name.
- A circuit saved for the first time while a project is open joins the project (`save_to`, which
  the Save dialog in `save_circuit` calls). The dialog is titled with the circuit's name and, for
  a new circuit, starts in the project folder.
- The shared app test fixture's chip runs a `.hex` file, so tests of other things are not
  affected by the sketches.

**LED displays** (asked for by the user; plan agreed 2026-11-26). Build in this order, letting the
user try each: (1) single LED, *done*; (2) 10-segment bar display, each LED with its own two
pins, *done*; (3) one-digit 7-segment with decimal point,
common cathode or common anode, *done*; (4) four-digit 7-segment sharing its segment pins, *done*;
(5) 14 or 16 segment, *skipped by the user* (do not propose it again).

- *Electrically real* (the user's choice over a logic indicator): needs a series resistor, shines by
  current. The Logic LED stays for quick checks.
- *Warning* on the schematic above 30 mA average (`leds::MOST_CURRENT`); nothing burns out.
- *Persistence of vision* (needed by multiplexed digits): `LedMeter` averages each current over
  20 ms of simulated time at real speed, less in slow motion.
- `ComponentKind::Led { colour }`; `LedColour::model` is the diode model (no library entry), also
  written by the SPICE export. Drawing is `Painter::led_light` and `too_much_current` in
  `canvas.rs`; the palette group is "Displays". The curve tracer does not list LEDs.
- *Bar display:* `ComponentKind::LedBar { colour }`, designator `DS`, one colour for all ten,
  anodes `A1`–`A10` on the left and cathodes `K1`–`K10` on the right, segment 1 at the top.
- *How a display works* (reuse this for the 7-segment parts):
  - `ComponentKind::led_segments` gives the colour and each LED's anode and cathode pin. Netlist
    checks, the SPICE export (one diode per segment, `DS1_3`), drawing and `LedMeter` go by it.
  - It is simulated as a `Composite` of real LEDs (`macromodel::led_display`); `lamps` says how
    many elements report through `Device::lamp_currents`. Each display's port names are a static
    list chosen in `led_display`.
  - Currents are listed by segment as `DS1.3` or `DS1.dp` (`ComponentKind::segment_name`,
    `lamp_name`): in a DC `OperatingPoint` in place
    of the part's own entry, and in a running circuit from `Sample::lamps` (`live_currents`).
    The multimeter refuses a display as a current probe and says to look under Values.
  - An LED of a display is unused if neither of its pins is joined, or if a pin often left open
    (`optional_pins`: a digit's `dp`) is not (`Netlist::unused_nets`): no unconnected-pin or
    floating-node warning and no voltages. A pin shared with a used LED still warns.
  - Drawing: `Painter::display_light`, with each segment's shape from `symbols::segment_area`.
    The 30 mA warning appears once per display and names the worst LED.
- *7-segment:* `ComponentKind::SevenSegment { colour, common }`, pins `a`–`g` and `dp` on the
  left and one `COM` on the right (a real part usually has two). A palette entry for each
  `CommonPin`, also switchable in the properties. Mirroring moves the pins to the other sides but
  leaves the digit the right way round (so its outlines are drawn by the canvas, not held in the
  symbol); rotating turns the digit, as it would a real part.
- *Four digits:* `ComponentKind::FourDigit { colour, common }`, pins `a`-`g` and `dp` on the left,
  `D1`-`D4` below their digits. LEDs are numbered eight to a digit (`digit_count`), named `1a` to
  `4dp`. Mirroring keeps the digits reading left to right, so `D1` is then under the last one.
- `pins()` returns static lists, so each variant (common cathode or anode, digit count) needs its
  own.
- *LEDs solve for their own series resistance* (`Diode::folded`, LEDs only; other diodes keep
  the internal node), so an LED adds no unknown. Tests in `parts_tests.rs` compare it with the
  same model as an ordinary diode. This was the first speed step, agreed with the user.
- **Speed** (the user tried a seconds counter on the four-digit display on 2026-11-26 and finds
  it fine as it is; do not take it further unasked). Benchmark: a chip multiplexing the four-digit display through
  eight resistors and four transistors, a digit every 3.8 ms, release build; the chip alone runs
  about 4.8 times real time. Simulated speed as a fraction of real time:

  | Largest step | Before folding | After |
  |---|---|---|
  | 40 µs (the default 1 ms/div time base, which counts even with the scope closed) | 0.30 | 0.46 |
  | 1 ms | 0.43 | 0.68 |

  That counter, with a digit every 5 ms, ran at 0.57 with no screen drawing. About 85 % of the time was in `solve_linearised` before folding, with a
  normal 2 to 5 Newton iterations, so it is the cost per solve. The matrix is mostly zeros, but
  skipping them inside `DenseLu` gained nothing and was not kept, and there are no subnormal
  numbers. Ideas, not tried, should speed come up again: a sparse solver behind `LinearSolver`
  that reuses its elimination order; a longer largest step for a chip circuit while no instrument
  is open. The benchmark was temporary and is not in the repo.
- *Text fault, not fixed:* the CD4066 hint in `properties.rs` and the context size hint in
  `settings_ui.rs` hold long runs of spaces mid-sentence (a lost line continuation).

## Gotchas

- Running the release exe locks `target\release\dunbrec.exe`. Close the app before rebuilding.
- At 2.5 V an ADC input reads 511 or 512 depending on source impedance (pin leakage). Tests
  accept both.
- When scripting file edits from Git Bash, heredocs can turn `\r\n` and `\` line
  continuations into literal characters. Prefer direct file edits for strings with escapes. In a
  Python script, a single `\` at the end of a line inside a normal string is a continuation and
  silently joins the lines, which is how stray runs of spaces got into a Rust string once.
- A long Python edit script inline in a Git Bash heredoc can fail to parse (the shell choked on
  it once, applying nothing); write the script to a file in the scratchpad and run that.
- To try something against a real model (Ollama or Claude Code) through the app's own code,
  append a temporary test module to the file, run it with `--nocapture`, restore the file and
  check nothing of it is left. Claude Code tries count against the user's plan: keep them few.
- Rebuilding while the app is running fails (the exe is locked). Close it normally first, so the
  unsaved-changes prompt still appears; do not kill it. From PowerShell, `CloseMainWindow()` on
  the `dunbrec` process asks politely; if the window stays open it is asking the user something.
- **Screenshots** (including `docs/images`, used by the readme) were made by patching the app
  temporarily so that it sets up a scene, sends `ViewportCommand::Screenshot` and quits; no
  script is kept. Points that went wrong once:
  - With no project open `update` returns early, so a hook at its end never runs: give the scene
    a project, or the window sits on the Projects screen.
  - Drop input events in `raw_input_hook` and retitle the window, or the user may take it for the
    real app and work in it.
  - The active circuit's instruments are the app's own fields (`bench`, `serial`), not
    `circuit.tools`.
  - Use the release build (the debug one shows "10% speed"), hide the file path above a source
    file (`location_note`), and give each run its own settings store.
  - Restore the patched files, check none of the code is left, and rebuild.

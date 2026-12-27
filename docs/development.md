# Developing Dunbrec

## Building and running

Build the Windows installer. It needs the WiX Toolset and its screens
(`dotnet tool install --global wix --version 5.0.2`, then
`wix extension add -g WixToolset.UI.wixext/5.0.2`):

```powershell
powershell -ExecutionPolicy Bypass -File tools\build-installer.ps1
```

This produces `target\installer\Dunbrec-<version>-x64.msi`, which installs Dunbrec to Program
Files or a folder the user chooses, adds a Start-menu shortcut and opens `.dbrproj` files with
Dunbrec. Or run from source:

```sh
cargo run --release -p dunbrec-app                     # empty schematic
cargo run --release -p dunbrec-app -- --example 2      # an example (1–27, see File → Add example)
cargo run --release -p dunbrec-app -- my.dbr           # open a file
cargo run --release -p dunbrec-app -- amp.cir          # import a SPICE netlist
cargo run --release -p dunbrec-app -- board.kicad_sch  # import a KiCad schematic
```

Nothing is shown without a project. An example or import waits on the Projects screen until one
is opened or created; a circuit file opens in the project that lists it, if one is found.

## Workspace

| Crate | Purpose |
|---|---|
| `dunbrec-core` | Schematic data model, units, device models, parts library, netlister |
| `dunbrec-io` | `.dbr` format, SPICE import/export, KiCad import, automatic layout |
| `dunbrec-sim` | Simulation engine: MNA, Newton-Raphson, DC/sweep/AC/transient, device models |
| `dunbrec-mcu` | ATmega328P and ATmega168 emulator (AVR core and peripherals), Intel HEX, a small assembler |
| `dunbrec-instruments` | Oscilloscope and multimeter signal processing |
| `dunbrec-app` | egui/eframe desktop application |

## Taking screenshots

`dunbrec --screenshot <file.png>` draws the app in a scene set up by the options, saves a picture
of the window and quits (`app/screenshot.rs`). It starts from new-person settings in a scratch
project that is deleted again, and reads and writes none of the person's own.

| Option | Meaning |
|---|---|
| `--example <n>` | Opens example `n` (from 1) in the scratch project |
| `--width <px>`, `--height <px>` | The window's size (default 1440 by 900; 800 by 500 at least) |
| `--show <names>` | Comma-separated: a ribbon tab (`edit`, `simulate`, `instruments`, `view`, `window`, `help`), `file` (the backstage), `fold`, an instrument (`scope`, `meter`, `logic`, `spectrum`, `fgen`, `serial`, `debugger`, `bode`, `transfer`, `tracer`), `code` (the first source file beside the schematic), `run`, `guide`, `about`, `shortcuts` |
| `--probe <slot>=<part>.<pin>` | Connects a probe: `scope1`..`scope4`, `logic1`..`logic8` or `spectrum`; e.g. `scope2=U1.out` |

The README's and the guide's pictures (`docs/images/`) were made like this, the oscilloscope one with
`--example 12 --show instruments,scope,run --probe scope1=V1.+ --probe scope2=U1.out`; the logic one
with example 8, `logic` and `logic1=U1.Q0` to `logic4=U1.Q3`; the Arduino one with example 11 and
`serial,code,run`. Instrument windows open where the app puts them: on the right, clear of the schematic.

## Checks

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
cargo test -p dunbrec-mcu --release speed -- --ignored --nocapture   # emulator speed
NGSPICE=<folder with ngspice_con> cargo test -p dunbrec-app ngspice   # DC and AC results against ngspice (skipped if not found)
NGSPICE=<folder with ngspice_con> cargo test -p dunbrec-app transients_match -- --ignored   # in time; about 40 s
python tools/make_icon.py   # regenerate assets/dunbrec.png and .ico
```

## Files from elsewhere

- Circuits, netlists, KiCad schematics, firmware and projects may come from anyone. Read them
  with `dunbrec_core::files`, which stops at a size limit, and give a loaded circuit to
  `Schematic::check` before using it.
- The simulator limits what it is given (`MAX_FREQUENCY`, `MAX_STATIONS`, connections that fit
  the part); a new reader or part needs its own limits.
- `robustness_tests.rs` in `dunbrec-io` and `dunbrec-mcu` feed the readers damaged files. Add a
  new reader to them.

## The engine

- **The transient scheduler owns time** (`transient.rs`): it lands steps on breakpoints and cuts
  them at watched threshold crossings. Digital inputs and MCU pins are watches on analog nets.
  Where no device stores energy (`Device::stores_energy`), the step after a breakpoint's first
  is a full one; otherwise steps are worked back up from a small one.
- **Logic parts** (`digital.rs`) are event-driven: Norton outputs with a ramp, inputs with VIH/VIL
  hysteresis.
- **Microcontrollers** (`mcu.rs`): each pin is a Norton device (25 Ω output, 35 kΩ pull-up, 1 GΩ
  floating). The chip runs ahead on a clone to its next event; the solver steps there and the clone
  is adopted. An earlier input crossing discards it and replays to the crossing, so timing is
  cycle-exact. Sync points that are not pin changes do not reset integration (`kink = false`).
- **User parts** (`dunbrec_core::subcircuit`, `spice::import_subcircuit`): a placed `ComponentKind::Subcircuit`
  holds its whole definition (pins, flattened elements, models, the SPICE text for export), so files
  need no library. The simulator runs it as a `Composite`. Pin and node names are interned
  (`&'static str`, 4 MiB cap). The user's own list is `Settings::my_parts`.
- **Integrated circuits** (`macromodel.rs`): a `MacroModel` is a small netlist, run by a
  `Composite` device with internal nodes `U1#<net>`; device indices still match netlist elements.
  - The 741 is the published Boyle macromodel, written twice: keep `macromodel::ua741` in step
    with its text in `dunbrec_core::opamp_subckt`, which SPICE export writes.
  - The LM358, TL072, NE5532, LM386, 7805 and LM317 are defined once, in `dunbrec_core::chips`: the
    simulator and the exported subcircuit both come from it. They are our own, from data sheet
    figures; don't paste in a maker's model file. A new op-amp needs its figures there and entries in
    `OPAMP_PARTS`, `opamp_subckt` and the properties help. `audio_ic_tests.rs` checks them.
  - One `OpAmp` part is one amplifier, also of a dual chip.
  - The regulators have no thermal shutdown. In their tests don't name a net `gnd`: it is
    ground.
  - The NE5532 has diodes across its inputs: a stiff source stepping a follower drives straight
    through them. The LM386's bypass capacitor takes about 0.3 s to settle at 10 µF.
  - The 555's analog half is a composite; its comparators and latch are a digital part
    (`timer555_logic`). `ic_tests.rs` checks data-sheet behaviour.
  - The TLC555 shares that logic. The LM393 is a digital part too (`lm393_logic`): a comparator
    driving a switch, so neither exports to SPICE. `single_supply_tests.rs` checks them and the
    LM358, whose PNP inputs and sharper lower clamp diode let it work down to ground.
- **Live edits** go through `Transient::update_element`; `Ok(false)` means a restart is needed.
- At 2.5 V an ADC reads 511 or 512, depending on source impedance.

## Transformers

- One `Transformer` part, with or without a centre tap; `ComponentKind::windings` gives the
  simulator and SPICE export the same windings. They simulate as coupled inductors
  (`CoupledWindings`): no saturation.
- Three settings keep rectifier circuits solvable and quick; a test fails without them.
  Winding currents are followed only to 1 µA (to a picoamp, leakage ringing against diode
  capacitance takes a hundred times the steps), each winding's equation is divided by its largest
  coefficient (or diode leakage is lost beside it: "singular"), and coupling is capped at 0.9999.
- SPICE export writes `L` and `K` lines with the winding resistance at each winding's outer end,
  so that a tapped secondary's coils meet; import makes a transformer only from two coils, or a
  primary and two equal halves in series.
- KiCad's `Transformer_1P_1S` and `_1P_SS` have no polarity dots: the top ends are taken to be
  in phase.

## Relays

- The coil (`relay.rs`) is the wire's resistance and the inductance in series, with a loss
  resistance of 100 times the coil's across both (`relay_coil_resistances`): it sets the
  switch-off spike. Its first step after any abrupt change is kept short (`Device::first_step`),
  or the spike is stepped over.
- The contacts are `SwitchDriver`s run by the digital engine, as the 555's switches are. The
  coil's current is watched as the voltage on the wire's resistance, once each way round.
- **A watched voltage must not jump.** With the losses across the inductance alone that voltage
  did, and the scheduler, cutting the step towards a crossing that stayed put, gave up with
  `TimestepTooSmall`.
- A relay differs from other digital parts: its inputs hold between the two thresholds, and a
  newer output event overtakes an older one, so a short pulse moves nothing.

## Radio

- The antenna (`radio.rs`) is the sum of its stations behind 25 Ω and 200 pF, with a 10 MΩ
  leak so that a pin joined only to capacitors does not float. It asks for 30 steps per cycle
  of its highest carrier (`STEPS_PER_CARRIER`), which keeps resonance within about 0.5 %.
  SPICE export writes it exactly, as three sine sources a station.
- A crystal radio takes about 50 million steps for each simulated second: some 5 ms of circuit
  time a second in a release build.
- The oscilloscope passes over points closer than it can use (`Scope::push`) and draws a
  crowded trace as its highs and lows (`thinned`).
- `earphones.rs` filters off the carrier and judges 10 ms of what is left for its strength and
  pitch.
- The 1N34A model is our own fit, not a maker's.

## The app

- **The simulation thread** (`live.rs`) has a short queue to the interface: it never waits in a
  way that stops it reading commands for long, and holds back when nothing is read. Dropping
  `LiveSim` asks it to stop and does not wait. Every long loop in it looks at that flag.
- Run other programs with `process::run_limited`, which gives them a time limit.
- `app.rs` holds the application's state and each frame; the rest of it is in `app/`, by
  subject.
- **Panels** (`dock.rs`, `PaneViewer` in `app/viewers.rs`) are `egui_dock` tabs; the ribbon (`app/ribbon.rs`, `app/ribbontabs.rs`: tabs, groups that fold when narrow, the File backstage), toolbar and
  status bar are fixed. The layout is saved apart from `Settings` and restored through `sanitize`;
  bump the `dunbrec.layout.v1` key if old layouts cannot express a change. In a split, `fraction`
  is the first child's share, whatever the crate's wording says.
- **Instruments** are windows drawn by `float::window`, inside the main window or popped out.
- **Open circuits** ([multi-document-editor.md](multi-document-editor.md)): `circuits` is never
  empty (a blank one, with `circuit_open` false, when none is open) and changes only through
  `add_circuit` and `close_circuit_at`. `switch_to` stops the simulation and swaps each circuit's
  instruments. The invisible `Pane::Workspace` tab keeps the central area from collapsing.
- **New to the project:** `offer_to_save` asks about a circuit with no file as soon as nothing
  else is being asked, and again when it is given a source file (`OpenCircuit::unasked`). Cancel
  closes the circuit (`cancel_new`). Tests that open an example inside a project must answer it. A circuit given at start gets the
  project's folder in `show_project`.
- **Edits:** go on with an edit that may span a save using `Document::continue_edit`, not
  `schematic_mut` (which is for changes that are not edits). Test saving while typing with real key
  events.
- **Crash recovery** (`recovery.rs`, `app/recover.rs`): each dirty circuit or program has a copy
  in `%APPDATA%\CodeGator\Dunbrec\data\recovery\<session>`, brought up to date at the end of a frame. A
  session holds a lock on its folder; one whose lock can be taken was not closed properly, and its
  copies are offered when their project is opened. Only `on_exit` removes a session's folder: don't
  do it on drop, which a panic also reaches. Copies are found by the project file's path, so a
  project renamed or moved after a crash is not offered them. State of a circuit that saving
  depends on must go in `Snapshot`. Only `start` turns it on, so tests don't touch the real folder.
- Ctrl+Tab is taken in `raw_input_hook`, before egui sees it.

## Projects and source files

- A project is a JSON file (`<name>.dbrproj`) listing its files relative to its folder
  (`project.rs`, no UI). Changes are written at once. The panel (`project_ui.rs`) only returns
  commands, which `run_project_command` carries out.
- A source named `.asm`, `.s`, `.ino` or `.cpp` is a file: its key in `Schematic.sources` and the
  chip's firmware field are its path relative to the circuit. The `.dbr` does not keep its text.
  A firmware field can also be a `.hex` path, empty, `source:<name>` (older, text in the circuit)
  or `builtin:<name>` (replaced by a sketch when the app opens it; the examples use it).
- `Schematic.sources` is `#[serde(default)]`, so the format version did not change.
- **The folder rule** (`fence.rs`): judge a path as written before touching the disk, pass the
  project folder to anything reading or writing a path named in a file (empty means nothing is
  inside). The simulator opens no file a circuit names: it asks a `FirmwareFiles`, which in the
  app is `fence::Files`, where the rule is applied. `Transient::new` reads nothing; use
  `Transient::with_firmware`. `fence::confine` also clears refused programs from the netlist, so
  that Checks says why.
- `pub` means other crates can use it. The `unreachable_pub` lint asks for `pub(crate)` (or
  `pub(super)`) otherwise.
- `project.rs` fails with a `ProjectError`, whose text is what the user is shown: give a new kind
  of failure its own variant, and match variants in tests, not words.
- Many public items still have no `///` comment: add them to the code you change, not all at
  once.
- Write the user's files with `dunbrec_io::safe::write`, never `fs::write`: it replaces a file
  only once the new one is complete and on the disk.
- A source file belongs to one circuit; opening or saving another that shares it offers a copy.
- **Outside changes:** `OpenCircuit::seen` holds what each file held when last read or written. A
  file changed only elsewhere is taken up; one changed both ways is asked about on saving.
- **A program file no chip runs** opens as an `OpenCircuit` with `program` set: an empty schematic
  with that one source, whose document path is the file. **`save_to` must return before
  `dbr::save` for it**, or the file is overwritten with a circuit. A circuit that comes to use the
  file takes it over (`gather_programs`).

## Importing

- SPICE and KiCad give `Part`s; `tidy::draw` draws them with wires if there are at most
  `MOST_WIRED` and the netlist matches, and otherwise `layout` joins them by labels.

## Assistant

- `ai.rs` has the providers; the Claude API key is kept in the Windows Credential Manager.
- Replies suggest changes in `dunbrec-set`, `-file`, `-newfile`, `-add` and `-remove` blocks (`edits.rs`,
  `part_edits.rs`). Apply is one all-or-nothing undo step. A new
  program is written by the app (`make_program`), as one made from the chip's properties is.
- Every added part is verified against the netlist: each pin on the asked net, no net joined, split
  or newly grounded. The `KINDS` table covers every palette part (tested).
- `part_edits` draws in turns while one gets somewhere: two-pin parts between existing nets, then
  chains, then parts of 3 to 8 pins (`try_wire_many`); what is left gets a tidy drawing
  (`tidy.rs`) or labels. How a drawing looks is not tested: render a few to judge a change.
  `name_chips` accepts the ways models write a chip's pin.
- Before those turns, `part_edits/rows.rs` draws alike chains of one suggestion (ending at ground
  or a name) from neighbouring pins on one side of a part in even rows, a whole group or none.
  It shares the clearance rules with single chains (`Around`).
- `part_edits/rewire.rs` moves a pin: it takes out the branch serving only that pin, draws a new
  one, and `holds` checks that the pins not being moved are connected as before.
- **Claude Code** (`ai/claude_code.rs`) runs with no tools in an empty temporary folder. It reads
  files named after `@` even so: each `@` sent is followed by a zero-width space. It adds the
  account email, Windows version, folder and date to requests. A result with `is_error` is a
  failure whatever its `subtype` says.

## Speakers

- A speaker is a composite of a resistor and its coil's inductance, which reports the resistor's
  current as its own (`MacroModel::through`). `speakers.rs` averages its power for the canvas.
- It makes no sound. Live sound needs a faster solver first: dense LU is 70 to 90 % of a step,
  about 4 µs a solve at 38 unknowns and 84 µs at 169, three or more solves a step. At steps of
  1/22050 s one op-amp ran at 1.8 times real time, two at 0.5, four at 0.14, a clipping LM386
  at 0.65. Skipping zeros gained only about 10 %; reusing a sparse elimination order is untried.

## Microphone

- A device of its own (`microphone.rs`): a current that falls away below about a volt. SPICE
  export writes only a sine current source.

## User guide

- `guide.rs` holds the text; its last section is made from `SHORTCUTS`, and its pictures are the
  README's, built in. A new palette group must be named in the Parts section (tested). A new
  part kind needs search words in `library.rs` (`search_words`).

## Parts list

- `parts_list.rs` makes the list, its window and the page to print. A new part kind must be given
  a line in `item`, and chips that hold several amplifiers belong in `amplifiers_per_chip`.
- Printing writes a page to the temporary folder and opens it in the web browser; a later print
  removes pages over a day old. The page's policy allows its one script by hash: change `SCRIPT`
  and `SCRIPT_HASH` together (a browser, not a test, shows whether they match).

## Updates

- `updates.rs` asks GitHub's latest-release address, sending only the name "Dunbrec", and builds
  every address from the version's numbers. Releases must keep tags of the form `v1.2.3`, an
  installer named `Dunbrec-<version>-x64.msi` and its line in `SHA256SUMS.txt`: installed copies
  depend on all three.
- Only a copy in `Program Files\Dunbrec` updates itself (`installed_here`). Redirects are followed
  only to the servers in `FILE_SERVERS` (`updates/download.rs`).
- `updates/install.rs`: a copy of the program in the temporary files (`--install-update`) waits for
  the app to close, checks the installer again while holding it against changes, runs
  `msiexec /passive`, and starts the app with `--after-update` and a report. The older version
  writes the report and the newer one reads it: keep the argument, and give new fields a serde
  default.
- Installed copies install only a release whose `SHA256SUMS.txt` has a valid minisign signature
  (`SHA256SUMS.txt.minisig`) from the key in `updates/update-key.pub`, embedded in the program and
  checked in `download::fetch` before the installer is asked for (`verify_sums`; `key` is `None`
  only for the tests' stand-in server). The maintainer signs with `tools/sign-release.ps1`; the
  private key (`%USERPROFILE%\.minisign\dunbrec.key`, passphrase-protected) is never in the
  repository or CI. The key is SLH-DSA, whose signatures are about 10 KB of text, hence
  `MOST_SIGNATURE`. A lost key can't be replaced for installed copies; rotating it means shipping
  a release signed with the old key that carries the new one. The installer is not
  Authenticode-signed. Copies older than the first signed release don't check.
- Tests never reach GitHub or run an installer: set the app's `updater` (`updates::Setup`) to
  `updates::stand_in`, `stand_in_files` and stand-in functions.

## Examples

- Each has a category and a line saying what it shows (`examples_ui.rs` lists them). Add new
  ones at the end of `examples()`: `--example N` counts in that order.

## LED displays

- `ComponentKind::led_segments` drives checks, SPICE export, drawing and `LedMeter`, which averages
  current over 20 ms so multiplexed digits look steady. Displays simulate as composites of real
  LEDs, which solve their own series resistance (`Diode::folded`).
- `pins()` returns static lists, so each variant needs its own.

## Other programs and releases

- Start other programs through `dunbrec_mcu::process` (full search paths only, no console
  window, stopping a whole process tree).
- The check (`check.yml`) and release workflows run fmt, clippy and the tests with a pinned
  toolchain, `--locked`. Raise the pinned version on purpose, in both.
- The check workflow's `Dependencies` job runs `cargo deny` with `deny.toml` (advisories,
  licences, sources), also weekly. It is not one of the checks the branch rules require. To run
  it here: `cargo install --locked cargo-deny`, then
  `cargo deny --locked check advisories sources licenses`.
- Lints for the whole workspace are in the root `Cargo.toml`; `unsafe` is forbidden.
- The release workflow uses no cache, on purpose. Actions must be pinned to a commit: GitHub
  refuses others.

## Pull requests and repository rules

- **Reviewing:** building runs a contributor's code (build scripts, macros, tests, and an editor's
  rust-analyzer), so read the changes on GitHub first. Look hardest at `.github/`, `tools/`,
  `installer/`, any `build.rs`, and changes to `Cargo.toml` or `Cargo.lock`. Read them before
  approving a workflow run too.
- Pull requests belong on the current version branch. Dependabot's come to `main`: move them.
- **GitHub rules** (Settings → Rules): no force push or deletion of `main`, `release` or version
  branches, for anyone; other changes to `main` and version branches come by pull request with
  the check `Checks` passing, and only admins update `release`, both with an admin bypass; `v*`
  tags can't be moved or deleted. Renaming the check's job means changing the rule.
- **Settings:** workflows get a read-only token and can't approve pull requests; every outside
  contributor's run needs approval; secret scanning with push protection, Dependabot, private
  vulnerability reporting and immutable releases are on.

## Traps

- A running release build locks `dunbrec.exe`. Close it normally (`CloseMainWindow()`), so it can
  ask about unsaved changes.
- Started from a Claude Code session, the app inherits `CLAUDE*` variables: clear them first.
- Write scripts that edit source to a file; shell heredocs mangle escapes and long scripts.
- Trying a real model through a temporary test: remove the test afterwards, and keep Claude Code
  tries few (they use the user's plan).
- Pictures: see "Taking screenshots"; use a release build for the README's, and `cargo build` to check how something looks.

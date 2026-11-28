# Dunbrec — handoff

Where the project stands, what was decided and what is open. How the code works is in
[docs/development.md](docs/development.md).

**Keep this file short:** replace lines rather than adding sections. No history, test steps or
quotes; git has those.

## Status (2026-11-28)

- **0.5.0** is released and published. **0.6.0** is in progress on branch `0.6.0`.
- New in 0.6.0: LED, bar and 7-segment displays; every chip's program is a visible file; the
  assistant adds every part, works through Claude Code too and formats its answers; Ctrl+S works
  while typing; source files stay inside the project folder; saving does not write over other
  programs' changes; program files no chip runs open in tabs of their own; a failed save cannot
  leave a file half-written; "Open file location" in the project's menus; faulty KiCad files
  no longer crash the app; a SPICE import is limited to 5,000 parts; Stop works on a silent
  assistant; Arduino builds time out; releases run the checks first (the workflow has not run
  yet); one unreadable setting no longer resets all;
  imports are drawn with wires; New project is a message box that can give the project a folder.
- **Not yet tried by the user:** formatted assistant answers, the new conversation on changing
  model, the bar display's bolder look, and several chains on neighbouring chip pins.
- 631 tests pass (2 ignored); clippy and fmt clean. Rust 1.99 (edition 2024, MSRV 1.90),
  Windows 11.

## Building and releasing

```sh
cargo run --release -p dunbrec-app -- --example 12   # examples 1–15
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
```

- Work branches are named after the version and merged into `main`.
- To release: merge into `main` and push `main:release`; the workflow drafts the GitHub release.
  Publish only when asked, after checking assets and checksums (`gh release edit v<version>
  --draft=false --latest`). Then branch the next version from `main`, with the version bumped.

## Decisions (agreed with the user)

**General**

- egui/eframe and our own Rust engine; ngspice is a development reference only, never shipped.
- Publisher CodeGator; GPL-3.0-only. Own AVR emulator, ATmega328P first.
- Explain technical options in plain terms, recommend one, and get agreement before planning it.
- The README stays a summary with screenshots. No user guide yet.
- Don't search the user's personal folders, or drive their mouse or keyboard, without asking.
  Window screenshots are fine.

**Interface**

- The user has poor eyesight: questions are large message boxes (`dialog.rs`), never small inline
  forms; one text-size setting scales everything.
- Destructive questions highlight the safe button. There is one unsaved-changes question.
- Nothing is reopened at startup: no project, no circuits.
- Instruments never dock. Popped-out window positions are not remembered, on purpose.
- No close-all buttons on tab bars. No "New folder" or File > New submenu; program files are made
  from a chip's properties.
- Problems with a circuit's files are reported only once it is open.
- Dropping a part keeps the Place tool. Releasing Ctrl drops an unfinished wire.
- Build and Run save first.
- A new project gets a folder of its own unless the user unticks it.
- Imported circuits are drawn with wires (up to 60 parts); KiCad's arrangement is not kept
  (keeping it was offered for later).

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

**Displays**

- LEDs are electrically real. No 14 or 16 segment display (don't propose it).
- Simulation speed with displays is acceptable; don't work on it unasked.

## Open items

1. **ngspice cross-check:** reference results for fixture circuits (about 0.1 % DC, bounded RMS
   error for transients), including the exported 741. Needs ngspice installed.
2. **Real Arduino firmware tests** do not cover `attachInterrupt` and `Timer1` interrupts,
   `tone()`, `pulseIn` or `shiftOut`.
3. **Assistant:** displays, chips and three-pin parts are added on labels only; no rewiring; it
   cannot create a program file, and replacing one can overwrite a file of that name; no logic
   analyser data in its context. Local models are weak at explaining circuits (untried idea: give
   them each net with everything on it).
4. **More chips:** LM358, TL072, LM393, TLC555.
5. **MCU firmware:** phases A–C built, D (more chips) not. See
   [docs/mcu-firmware-development.md](docs/mcu-firmware-development.md).
6. **Not supported:** SPI, I²C, EEPROM, watchdog, serial receive; temperatures other than 27 °C,
   MOSFET above level 1, more than one logic family; KiCad hierarchical sheets, SPICE `.param`
   expressions, EXP/SFFM sources.
7. **Projects:** no multi-file C++ builds, build cache or search; a chip's program list shows only files its circuit already has; the installer's project-file
   association is untried.
8. **Small fault, not fixed:** source text boxes take their id from the file name alone, so
   same-named open files may share a cursor and undo (untested).
9. **Unexplained:** once, saving after a Notepad change asked no question and kept Dunbrec's text;
   it did not happen again. If it does, record the file's changes while repeating the steps.

## Offered, not agreed (ask first)

- Warn on an assistant card when new parts join nothing but ground.
- Warn when a chip pin carries more than 20 mA.
- Fan chains on neighbouring pins into evenly spaced rows.

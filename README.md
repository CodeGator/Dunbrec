# Dunbrec

Dunbrec is a toolbox for circuit designers, a desktop application for Windows. Draw a circuit, run
it, and watch it work with virtual instruments. Analog parts, digital logic and an Arduino-style
microcontroller running your own code can all share one circuit.

<p align="center">
  <a href="https://github.com/CodeGator/Dunbrec/actions/workflows/check.yml?query=branch%3Amain"><img alt="Check status" src="https://img.shields.io/github/actions/workflow/status/CodeGator/Dunbrec/check.yml?branch=main&style=flat-square&label=check&labelColor=16222c&logo=github&logoColor=white"></a>
  <a href="https://github.com/CodeGator/Dunbrec/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/CodeGator/Dunbrec?style=flat-square&label=release&labelColor=16222c&color=fad21e"></a>
  <a href="LICENSE"><img alt="License: GPL-3.0-only" src="https://img.shields.io/badge/license-GPL--3.0--only-fad21e?style=flat-square&labelColor=16222c"></a>
  <br>
  <img alt="Runs on Windows x64" src="https://img.shields.io/badge/runs%20on-Windows%20x64-fad21e?style=flat-square&labelColor=16222c">
  <img alt="Written in Rust" src="https://img.shields.io/badge/written%20in-Rust-fad21e?style=flat-square&labelColor=16222c&logo=rust&logoColor=white">
  <img alt="Unsafe code is forbidden in Dunbrec's own crates" src="https://img.shields.io/badge/unsafe%20code-forbidden-fad21e?style=flat-square&labelColor=16222c">
  <a href="CONTRIBUTING.md"><img alt="Pull requests are welcome" src="https://img.shields.io/badge/pull%20requests-welcome-fad21e?style=flat-square&labelColor=16222c"></a>
  <a href="https://github.com/CodeGator/Dunbrec/discussions"><img alt="Join the discussions" src="https://img.shields.io/badge/discussions-join%20in-fad21e?style=flat-square&labelColor=16222c&logo=github&logoColor=white"></a>
</p>

<p align="center">
  <a href="https://github.com/CodeGator/Dunbrec/releases/latest"><img alt="Download Dunbrec for Windows" height="40" src="https://img.shields.io/badge/Download%20for%20Windows-16222c?style=for-the-badge"></a>
</p>

![An op-amp circuit running, with its input and output on the oscilloscope](docs/images/oscilloscope.png)

## Features

- **Draw circuits** with analog, digital, switch and integrated-circuit parts, including real
  transistors and diodes.
- **Simulate live**, and flip switches, turn potentiometers or change values while it runs.
- **Measure** with an oscilloscope, multimeter, function generator, Bode plotter, curve tracer,
  logic analyser and spectrum analyser.
- **Program a microcontroller** in Arduino C++ or assembly, then debug it and read its serial
  output.
- **Organise your work** in projects, with several circuits open at once.
- **Exchange designs** by importing SPICE and KiCad files and exporting to SPICE.
- **Ask an assistant** (optional) to help troubleshoot, and approve any change it suggests.

## Screenshots

**An Arduino sketch beside its circuit, with the serial monitor**

![An Arduino sketch shown beside the schematic, with the serial monitor open](docs/images/arduino.png)

**Digital logic on the logic analyser**

![A four-bit counter running, with its signals on the logic analyser](docs/images/logic.png)

## Feedback and contributing

The most useful help is to try Dunbrec with your own circuits and programs and report what goes
wrong on the [Issues page](https://github.com/CodeGator/Dunbrec/issues), with the circuit, or source
file when you can share it. Pull requests are welcome too: please read
[how to contribute](CONTRIBUTING.md) first.

## Development

Dunbrec is written in Rust. To build it, see the [development notes](docs/development.md).

## License

Copyright © 2026 CodeGator. Dunbrec is free software under the
[GNU General Public License, version 3 only](LICENSE), without any warranty. Copies obtained while
it was published under the MIT licence (before 2026-11-21) stay under that licence.

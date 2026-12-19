# Changelog

All notable changes to NordDrum Trainer. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [0.2.1] - 2026-12-19

### Added
- A second Mac app for older Macs: **macOS 10.13 - 10.15** (High Sierra, Mojave, Catalina) on
  Intel, as `NordDrum-Trainer-v0.2.1-macos-legacy-intel.zip`. The universal app stays for
  macOS 11 or later (Apple Silicon and Intel).
- `scripts/package-macos.sh legacy` builds the older-Mac app; the release workflow builds both.

### Fixed
- Float literals that newer Rust compilers warn about (they will become errors in a future Rust
  version).

## [0.2.0] - 2026-12-08

First release with ready-made packages for macOS, Linux and Windows.

### Added
- Release packages: a universal macOS app (Apple Silicon and Intel) with its icon, a Windows x64
  build and a Linux x64 build (binary, icon and desktop entry).
- A GitHub Actions workflow that tests and builds all three platforms and publishes the release
  with these notes whenever a `v*` tag is pushed.
- Packaging scripts: `scripts/package-macos.sh` and `scripts/package-linux.sh`.
- `--version` on the command line; the window title shows the version.
- README with screenshots, download and install notes.

### Changed
- Windows release builds open without a console window.
- Release builds are smaller and faster (thin LTO, stripped).

### What's in this version
- **Pads**: set up the Nord Drum 3P over MIDI, with a Learn button per instrument.
- **Grooves**: notation and a grid editor (several bars, 8ths or 16ths, time signatures, optional
  R/L hands), kept in groups that open and close all at once, saved and loaded as single grooves or
  whole groups.
- **Play a groove**: hear any groove four times with built-in drum sounds (crash, hi-hat, snare,
  three toms, bass drum) at a tempo you choose, with a playhead running through the notes.
- **Built-in grooves** from the practice sheets: 1 Bar and 2 Bar Groove Examples, First Fills,
  Snare Variations (1 Bar and 2 Bar), Kick and Snare Combinations, Fill Variations - Combo Rhythms.
- **Songs**: pick songs from a music folder, with automatic tempo and beat detection, fine tuning of
  tempo and beat shift, and "Tempo & beat learn" by tapping on the pads.
- **Play**: with a song or dry with a metronome; Easy / Medium / Hard grooves per song; timers from
  15 s to endless; a one-bar count-in; live scoring (perfect, good, miss, extra, streak, points).
- **Slow down**: practise a song at 40-120 % of its tempo without changing its pitch; the bars,
  click and notes follow it.
- **History**: a practice calendar with day, week and month charts.
- **App icon** in the look of the drum module.

## [0.1.0] - 2026-12-08

Development snapshot (commit "V0.1"); no packages were built.

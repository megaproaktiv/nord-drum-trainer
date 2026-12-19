<p align="center">
  <img src="Assets/icon.png" width="128" alt="NordDrum Trainer icon">
</p>

<h1 align="center">NordDrum Trainer</h1>

<p align="center">
  A desktop drum-practice app for the Nord Drum 3P: grooves with notation, play-along songs,
  a metronome, live scoring and a practice history.<br>
  macOS · Linux · Windows
</p>

![Play screen: practising a groove with live scoring](docs/screenshots/play.png)

## Features

- **Pads**: connect the drum over MIDI. Pads 1–6 are matched to bass drum, snare, three toms and
  hi-hat out of the box, and each instrument has a Learn button. No drum at hand? The keyboard
  stands in for the pads.
- **Grooves**: notation plus a click-to-edit grid with several bars, 8ths or 16ths, time signatures
  and optional R/L hands. Grooves are kept in groups and can be saved and loaded one by one or as a
  whole group. Built-in groups come from the practice sheets (groove examples, first fills, snare
  variations, kick and snare combinations, combo fills).
- **Play a groove**: hear any groove four times with built-in drum sounds (crash, hi-hat, snare,
  toms, bass drum) at a tempo you choose.
- **Songs**: pick MP3s from your music folder. Tempo and beat are detected automatically, and you
  can fine-tune them or tap them in on the pads ("Tempo & beat learn").
- **Play**: practise with a song or dry with a metronome. You get Easy / Medium / Hard grooves per
  song, timers from 15 s to endless, a one-bar count-in and live scoring (perfect, good, miss,
  extra, streak, points).
- **Slow down**: practise a song at 40–120 % of its tempo without changing its pitch; the bars,
  click and notes follow it.
- **History**: a practice calendar with day, week and month charts.

| Grooves: hear and edit a groove | History: your practice calendar |
| --- | --- |
| ![Grooves screen](docs/screenshots/grooves.png) | ![History screen](docs/screenshots/history.png) |

![Pads screen: MIDI setup](docs/screenshots/pads.png)

## Download

Get the latest version from the [Releases page](../../releases/latest):

| System | File |
| --- | --- |
| macOS 11 or later (Apple Silicon and Intel) | `NordDrum-Trainer-vX.Y.Z-macos-universal.zip` |
| macOS 10.13 - 10.15: High Sierra, Mojave, Catalina (Intel) | `NordDrum-Trainer-vX.Y.Z-macos-legacy-intel.zip` |
| Windows 10/11 (64-bit) | `NordDrum-Trainer-vX.Y.Z-windows-x64.zip` |
| Linux (64-bit) | `NordDrum-Trainer-vX.Y.Z-linux-x64.tar.gz` |

- **macOS**: unzip and drag *NordDrum Trainer* into *Applications*. The app is not notarized by
  Apple, so the first time right-click it and choose **Open**, then confirm.
- **Windows**: unzip and start *NordDrum Trainer.exe*. If SmartScreen warns, choose
  *More info → Run anyway*.
- **Linux**: unpack and run `./norddrum-trainer`. It needs ALSA (for sound and MIDI) and GTK 3
  (for file dialogs). The archive also contains an icon and a `.desktop` file.

Your settings, grooves and history are stored only on your computer
(macOS: `~/Library/Application Support/NordDrum Trainer`).

## Build from source

You need [Rust](https://rustup.rs) (stable).

```sh
cargo run --release
cargo test
```

On Linux, install the development packages first, for example on Debian/Ubuntu:

```sh
sudo apt-get install pkg-config libasound2-dev libgtk-3-dev libxkbcommon-dev \
  libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev
```

Packages:

- `scripts/package-macos.sh` builds the universal `.app` for macOS 11 or later and a zip in `dist/`;
  `scripts/package-macos.sh legacy` builds the Intel app for macOS 10.13 - 10.15.
- `scripts/package-linux.sh` builds the Linux tarball.
- Pushing a `v*` tag runs the [release workflow](.github/workflows/release.yml), which builds all
  three systems and publishes a GitHub release with the notes from [CHANGELOG.md](CHANGELOG.md).

## Licence

[Apache License 2.0](LICENSE).

Nord and Nord Drum are trademarks of Clavia DMI AB. This is an independent hobby project and is
not affiliated with or endorsed by Clavia.

# Core Meter

A small, quiet system meter for the [WinRust](https://github.com/HuhDept/WinRust) taskbar. One thin bar for each physical core, and the numbers you pick beside them, always in two short lines.

WinRust has CPU, RAM, GPU, VRAM and network widgets of its own. Core Meter is for you if you want them **on one monitor only**, each core by itself, how busy a disk is, or everything in less room.

![A mix of graphs and texts](store/mixed.png)

![Only graphs](store/graphs.png)

![Only texts](store/texts.png)

![As it starts: cores and RAM](store/default.png)

## What it shows

Right-click the meter and pick:

- **CPU, RAM, GPU, VRAM, Disk, Network**: each one off, as a graph, as text, or both. *Show all as* changes all that are on at once.
- The graph of the CPU has a bar for each physical core, or a single one (*Simple*). *Automatic* uses one bar when there are more than 16 cores. The other graphs show the last six seconds.
- **GPU** and **VRAM** let you choose the card, **Disk** the drive, if there is more than one. **Network** is in MB/s or Mb/s (`1.4M` is 1.4 of them, `34K` a thousandth).
- **Monitor**: the primary one, the others, all, or a certain one.
- **Position**: beside the tray or at the left end of the bar.
- **Start with Windows**.

The same choices are words in `%APPDATA%\WinRust Core Meter\settings.ini`, plus a few more: a distance from the edge, and any mix of monitors (`monitors = 1 3`). A change shows within a second.

It starts with the cores and RAM on the monitors other than the primary one. With one monitor, it shows there.

## Install

1. Get `core-meter.zip` from the [releases](https://github.com/artor410/winrust-core-meter/releases), or install it from the WinRust Store.
2. Run `core-meter.exe`. From the Store it is in `%LOCALAPPDATA%\WinRust\store\Core Meter`.
3. Right-click the meter and tick *Start with Windows*.

Before an update, choose *Exit* in the menu. Before removing it, run `core-meter.exe --uninstall`: that ends it and takes back the autostart entry and the settings.

The program is not signed, so SmartScreen may ask about it the first time.

## Good to know

- It needs a WinRust bar that lies along the top or the bottom from end to end. On a side bar or a dock it stays hidden.
- A core shows the load of its busier thread: with one thread at 100% the core has little left to give, and an average would say it is half free.
- CPU is the share of time the processor was not idle. Task Manager also counts the clock speed, so its number can be higher.
- A load of 95% or more changes its colour.
- GPU is the busiest engine of the card. Disk is the active time of the physical disk the drive is on.
- The graph of the network has no fixed top: it is scaled to the fastest of the last six seconds.
- Network counts real adapters only, so traffic through a VPN is not counted twice.
- It asks for no administrator rights, sends nothing anywhere, and only looks at the bar: nothing of WinRust is changed.
- About 250 KB, 3 MB of private memory, and about 0.1% of a Ryzen 5 5600 with everything on.

## Build

```
cargo test
cargo build --release
```

## License

MIT or Apache-2.0, as you like. Parts come from WinRust, see [NOTICE](NOTICE).

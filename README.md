# Core Meter

A small, quiet system meter for the [WinRust](https://github.com/HuhDept/WinRust) taskbar. One thin bar for each physical core, and the numbers you pick beside them.

![CPU cores, CPU and RAM](store/default.png)

![Everything switched on](store/all.png)

![Simple mode: one bar](store/simple.png)

## What it shows

Right-click the meter and pick:

- **Cores**: a bar for each physical core, one bar for the whole processor, or none. *Automatic* uses one bar when there are more than 16 cores.
- **CPU, RAM, GPU, VRAM, Disk**: in percent, each on or off. A value of 95% or more changes its colour.
- **Graphics card** and **Which disk**, if there is more than one.
- **Monitor**: the primary one, the others, all, or a certain one.
- **Position**: beside the tray or at the left end of the bar.
- **Start with Windows**.

The same choices are words in `%APPDATA%\WinRust Core Meter\settings.ini`, plus a few more: a distance from the edge, and any mix of monitors (`monitors = 1 3`). A change shows within a second.

By default it shows the cores, CPU and RAM on the monitors other than the primary one. With one monitor, it shows there.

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
- GPU is the busiest engine of the card. Disk is the active time of the physical disk the drive is on.
- It asks for no administrator rights, uses no network, and only looks at the bar: nothing of WinRust is changed.
- About 220 KB, 3 MB of private memory, and less than 0.1% of a Ryzen 5 5600.

## Build

```
cargo test
cargo build --release
```

## License

MIT or Apache-2.0, as you like. Parts come from WinRust, see [NOTICE](NOTICE).

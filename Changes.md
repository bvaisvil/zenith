# Changelog

All notable changes to Zenith are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Dates are the GitHub release dates.

## [Unreleased]

### Added

- `H` shows or hides the threads of each process in the process table. On Linux the table listed every userland thread as a row of its own; these are now hidden by default, as in `top`.

### Changed

- The title bar shows the OS or distribution name and version, such as `macOS 15.6.1` or `Ubuntu 24.04`, instead of the kernel name and version.
- CPU architecture has also been added to the title bar.
- Uptime on macOS includes time spent asleep, matching the `uptime` command.
- Host information, uptime, CPU frequency and the check for another running copy of Zenith use `sysinfo` instead of `heim`.
- Signals are now sent with libc not heim
- disk I/O now comes from `sysinfo` instead of `heim`
- Network interfaces info comes from `nix` instead of `heim`
- On Linux, the IO wait and swap wait of a process are summed over all of its threads, now that threads are hidden by default. Like CPU%, they can go above 100%.

### Fixed

- The CPU title showed 0 MHz on Apple Silicon. It now shows the maximum frequency of the performance cores.
- On Linux, the CPU frequency is averaged over all cores, not just the first ten.
- on macOS, individual disks showed no read or write activity.
- on some linux + arm bogomips would be returned we now don't report frequency in those instances
- On Linux, the thread total counted each process's threads again for every thread row.
- No longer asks about a database tick of 0 when it finds history written by a version before 0.14. That history can't be read, so a new database is started. ([#126])
- Starting Zenith after a long break no longer uses a large amount of memory to fill in the time it wasn't running.
- Loopback traffic is no longer counted as network activity.

## [0.15.2] - 2026-12-24

### Changed

- Upgraded `ratatui` to 0.30 and `crossterm` to 0.29. ([#200])
- Only the percentage is colored in the `MEM` and `SWP` readouts, not the byte counts. ([#195], @hirehamir)
- CPU and GPU temperatures are formatted consistently: normal CPU temperatures are green, and GPU temperatures show a degree symbol. ([#197], @Ali-Karaki)
- GPU support is only compiled in when building for Linux with the `nvidia` feature. ([#196])

### Fixed

- Per-process GPU usage is now added up across all NVIDIA cards, includes the first card, and resets when a process stops using the GPU. ([#198], [#199])
- Sorting the process table by nice value in NVIDIA builds. ([#196])

### Security

- Updated `bytes` to 1.12.2 (RUSTSEC-2026-0007). ([#200])
- Updated `lru` to 0.18.5 (RUSTSEC-2026-0002, RUSTSEC-2026-0253). ([#200])
- Updated `event-listener` to 5.4.2 (RUSTSEC-2026-0221). ([#200])
- Updated `serde_json` to 1.0.157 (RUSTSEC-2026-0649, RUSTSEC-2026-0650, RUSTSEC-2026-0659) and `rand` to 0.8.8 (RUSTSEC-2026-0097), and removed `rkyv` (RUSTSEC-2026-0001, RUSTSEC-2026-0235). These were in the lockfile but not compiled into Zenith. ([#200])

## [0.15.1] - 2026-09-02

### Changed

- The interface stays responsive while scrolling, because all waiting input is handled before redrawing. ([#190], [#192])
- Updated `starship-battery` to 0.11. **Building now requires Rust 1.89 or later.** ([#193])

### Fixed

- The CPU title no longer shows an empty `TEMP []` when there are no temperature sensors. ([#188], @fionny-darmawan)
- Out-of-bounds error when drawing the highlighted process row. ([#192])
- Typo in the NVIDIA error message. ([8231d35](https://github.com/bvaisvil/zenith/commit/8231d35), @Jah-yee)

## [0.15.0] - 2026-05-08

### Added

- Peak values in the single-process view. ([#182])

### Changed

- Switched from a forked `sysinfo` to the published 0.37 release. ([#180])

### Fixed

- The Graphics Devices and File Systems lists now scroll to keep the selected item visible. ([#160], [#186], @vincentqb)
- Cargo's deprecation warning about `.cargo/config`. ([#178], @hirehamir)

## [0.14.3] - 2026-01-09

### Fixed

- Incorrect memory usage on macOS. ([#161], [#175])
- Compiler warnings. ([#174], @hirehamir)

## [0.14.2] - 2025-12-30

### Added

- A "Total" graphics device that combines all cards, shown when there is more than one.
- Red and blue color coding for high and low temperatures. ([#169], [#170], @hirehamir)

### Changed

- Upgraded dependencies. ([#162], @alexmaco)

### Fixed

- Section height options were ignored on systems without a GPU. ([#153], [#155])
- Crash when sorting the process table. ([#167], [#168])

## [0.14.1] - 2024-05-01

### Changed

- Switched from the unmaintained `tui` to `ratatui`, and upgraded other dependencies. ([#139], @alexmaco)
- Switched from the unmaintained `users` to `uzers`. ([#146])
- The error for mismatched database tick values now shows the database path. ([#127], [#128], @noyez)
- Even spacing between elements when the temperature is shown. ([#140], @alexmaco)

### Fixed

- Crash when pressing the arrow keys in an empty graphics section. ([#141], @alexmaco)

### Security

- Updated `linux-taskstats` to 0.5.0 to resolve a Dependabot alert.

## [0.14.0] - 2023-02-24

### Added

- A "Total" entry in File Systems that adds up all disks.
- Top process by IO wait in the disk section (Linux).
- Peak CPU usage.
- NVIDIA driver version in the graphics section.
- Highlighting for temperature, CPU usage and power.
- The `i` key opens the section selection screen, as well as `F1`.

### Changed

- The user ID is shown when no user name can be found.
- Clearer messages when database files can't be opened.
- Switched to `starship-battery` for battery information.
- Updated dependencies. ([#116], @alexmaco)

### Fixed

- Installing failed because `build/static/zenith.base` was missing. ([#120])
- Zenith only used half the screen on start in tmux and byobu. ([#124])
- Compilation on nightly Rust. ([#117], @macmv)

### Security

- Updated dependencies flagged by `cargo audit`. ([#98])

## [0.13.1] - 2022-04-15

### Fixed

- "Index out of bounds" crash when cycling past the outer columns. ([#96], thanks to @murlakatamenka)

## [0.13.0] - 2022-03-09

### Added

- Charts of historical disk space usage.
- IO wait metrics when running as root on Linux.
- `Shift`+`Tab` cycles through sections backwards. ([#108], @alexmaco)
- Highlighting of the top users of each resource in the process table.

### Changed

- **Key bindings:** `/` now filters the process table (was `f`), and `;` now reverses the sort order (was `/`). ([#111], @alexmaco)
- Zenith can start while another instance is running, and shows a warning. ([#109], @alexmaco)
- Charts are more responsive. ([#114], @alexmaco)
- The process table header and highlighted row are easier to read.
- Updated dependencies. ([#99], [#106], @alexmaco)

### Fixed

- Disk refresh and temperature display. ([#97], @alexmaco)
- Incorrect temperatures. ([#101])
- Title bar length calculation. ([#112], @alexmaco)

## [0.12.0] - 2021-01-13

### Added

- Section selection screen for showing and hiding sections (`F1`).
- `Home` and `End` keys scroll the process table. ([#84], @alexmaco)
- Support for Apple M1 (arm64).

### Changed

- Updated `nvml-wrapper` to 0.7. ([#89], thanks to @alexmaco and @Cldfire)

### Fixed

- Compilation on nightly Rust. ([#85], [#90], @svenstaro)

### Security

- Updated `heim`, `futures`, `crossterm` and `signal-hook` to pick up vulnerability fixes.

## [0.11.0] - 2020-10-25

### Added

- Grid view for systems with many CPU cores. ([#60], @alexmaco)
- Memory usage is shown as an amount as well as a percentage. ([#66], @sumwale)
- Support for building a Debian package. ([#68], @sumwale)

### Changed

- Section heights are now percentages. ([#76], @sumwale)
- Zenith asks what to do when options conflict.
- Upgraded `tui` to 0.12 and updated other dependencies. ([#75], [#80], @alexmaco)
- NVIDIA support is detected with `nvidiactl` instead of `nvidia-uvm`. ([#79], @sumwale)

### Fixed

- Network and disk speeds were overstated when the refresh interval was longer than one second. ([#64])
- The mean is now calculated from the part of the chart on screen.
- `Tab` no longer stops on hidden sections.
- Paths are shown for processes that have no arguments. ([#69], [#70], @sumwale)

## [0.10.1] - 2020-09-12

### Fixed

- Crash on ARMv7 Linux. ([#61], thanks to @lexxvir)
- Zenith couldn't start if parent directories of its data directory were missing. ([#62], thanks to @phaus)
- The terminal is restored on exit. ([#63], @samoylovfp)

## [0.10.0] - 2020-07-06

### Added

- Support for multiple GPUs.
- CPU temperature on macOS and Linux, where sensor drivers are available.
- `Page Up` and `Page Down` scroll the process table. (@alexmaco)
- The process list pauses reordering briefly while you select a process. (@alexmaco)

### Changed

- Returning from the single-process view with `b` keeps the previously highlighted row. (@alexmaco)
- Migrated from `termion` to `crossterm`. ([#46])
- Updated `tui` to 0.9.5. (@alexmaco)
- Improved performance. (@alexmaco)

### Fixed

- Memory leak. ([#33], thanks to @alexmaco and @Byron)

## [0.9.2] - 2020-05-29

### Fixed

- Restored `Cargo.lock`, which had been removed by accident.

## [0.9.1] - 2020-05-28

### Fixed

- The `p` key toggles paths again.
- Failure to compile `heim-cpu`. ([#43])

## [0.9.0] - 2020-05-19

### Added

- NVIDIA GPU support on Linux (build with `--features nvidia`). ([#30])
- Setting a process's priority from the process view.
- Uptime in the title bar.
- Top reader and writer in the disk charts.

### Changed

- Data is now stored in the system cache directory (`~/.cache/zenith` on Linux) instead of `~/.zenith`. (thanks to @VojtechStep)
- The lock file records Zenith's process ID, so Zenith starts normally after being killed unexpectedly. (@alexmaco)
- Special and read-only Linux file systems are hidden. (@alexmaco)
- Chart history is saved to disk less often.

### Removed

- The `sled` dependency. ([#36])

### Fixed

- Crash when moving past the end of the process table.
- LUKS mounts were missing from File Systems. ([#28])

## [0.8.2] - 2020-04-10

### Fixed

- Crash when scrolling past the end of a filtered process table.
- Crash after killing a process from a filtered process table.
- The screen wasn't cleared before and after running on a TTY. ([#23])

## [0.8.1] - 2020-04-04

### Changed

- The path toggle (`p`) behaves more like htop's. ([#15])

### Fixed

- Crash when scrolling past the end of the process table after filtering.

## [0.8.0] - 2020-04-02

### Added

- Battery widget showing charge, time to charge or discharge, and energy used. ([#2])
- Filtering of the process table.
- `p` key to show or hide process paths. ([#15])
- Help screen (`h`).

### Fixed

- The lock file wasn't cleaned up when Zenith was closed by a signal. ([#17])

## [0.7.7] - 2020-03-27

### Changed

- Chart history is stored in a simpler file format instead of `sled`. Existing databases are migrated.

### Fixed

- High memory use. ([#10])
- Slow startup caused by very large databases. ([#12])
- Virtual memory usage was reported too high. ([#14])
- ZFS pools were missing from File Systems. ([#9])

## [0.7.6] - 2020-03-25

### Changed

- Charts update steadily while zoomed.

### Fixed

- Process IDs longer than five digits on Linux. ([#11])

## [0.7.5] - 2020-03-17

### Added

- One week of chart history is saved between runs.
- Charts can be moved back to an earlier point in time.

### Fixed

- Error on start when `~/.zenith` didn't exist. ([#1])

## [0.7.4] - 2020-03-02

### Added

- More usage documentation.
- `Ctrl`+`C` exits Zenith.

## [0.7.2] - 2020-02-23

### Added

- `Tab` switches the selected section, `e` expands it and `m` minimizes it.

### Changed

- Reworked the layout of the process overview.

### Fixed

- The top cumulative process is shown even if it has exited.
- Reused process IDs are handled correctly.

## [0.7.1] - 2020-01-25

### Added

- Process details, opened by pressing `Enter` on a process.
- Suspending, resuming, killing and terminating processes.
- Zooming charts in and out with `+` and `-`.

## [0.5.6] - 2019-12-15

First GitHub release.

### Added

- Charts for CPU, memory, network and disk usage.
- Process table with sorting and keyboard navigation.
- Lists of network interfaces and disks.
- Options for the refresh rate and section heights.

# Zenith 

## In terminal graphical metrics for your *nix system written in Rust

<img src="./assets/zenith_screenshot.png" alt="Running zenith on alacritty on MacOS">

## Features

- Optional CPU, Memory, Network, and Disk usage charts
- Quick glances at Disk free space, NIC IP addresses, CPU frequency
- Highlight top users of CPU, Memory, & Disk
- Battery percentage, time to charge or discharge, power used
- A top-like filterable process table that includes per process disk usage
- Change process priority
- Zoomable chart views (with support to scroll back in time)
- Managing processes with signals
- Performance data saved between runs
- GPU Utilization Metrics for NVIDIA (with `--features nvidia`) and Arm Mac GPUs , including per-process GPU usage
- Disk free space charts
- [Delay accounting](https://www.kernel.org/doc/html/latest/accounting/delay-accounting.html) (on Linux when running zenith with root permissions)

<img src ="./assets/zenith_with_gpu.png" alt="zenith running on linux in iTerm2">


## Planned Features

- CPU steal percentage and general virtualization awareness
- Sensor Temperature charts
- Per process network usage (Linux)
- Messaging about adverse system events, like errors in kernel ring buffer (Linux)
- Docker support
- ZFS (pool status)
- GPU utilization metrics for AMD GPUS
- Disk metrics like IO ops / latency
- Support Memory pressure

## Current Platforms

- Linux
- MacOS

## Planned Platforms

- BSD (OpenBSD/FreeBSD)
- Perhaps Redox OS.

## Installation

<a href="https://repology.org/project/zenith/versions"><img src="https://repology.org/badge/vertical-allrepos/zenith.svg" alt="Packaging status" align="right"></a>

### Binary

Download one of the compiled [releases](https://github.com/bvaisvil/zenith/releases).

### Debian/Ubuntu based Linux distributions (64-bit)

The latest 64-bit deb packages are available [here](https://github.com/bvaisvil/zenith/releases) and require glibc 2.34 or later (Debian >= 12 or Ubuntu >= 22.04)

You can also install and update the `.deb` packages we publish in our GitHub releases page using [deb-get](https://github.com/wimpysworld/deb-get).
First install `deb-get` using these commands in a terminal:
```bash
sudo apt install curl
curl -sL https://raw.githubusercontent.com/wimpysworld/deb-get/main/deb-get | sudo -E bash -s install deb-get
```
Then install zenith using the following command in terminal:
```bash
deb-get install zenith
```
Once zenith is installed it can be kept upto date using:
```bash
deb-get update
deb-get upgrade
```
### Arch Linux

zenith is available in the [extra repository](https://archlinux.org/packages/extra/x86_64/zenith/) and can be installed with [pacman](https://wiki.archlinux.org/title/Pacman):

```bash
pacman -S zenith
```

There are also packages available in the AUR: zenith-git and zenith-bin

The zenith-bin package uses the deb package mentioned in previous section and can be used to avoid building the package from source. The first two depend on rust/cargo and it is recommended to install the rustup package from AUR instead of the rust package from official repositories. This allows for easy installation of rust components as per what rust officially documents. You will need to install a toolchain separately with rustup so use something like:

```bash
yay -S rustup
rustup toolchain install stable
rustup default stable
```

Change the 'stable' toolchain above to beta/nightly/... if you have some specific preference. After this install the preferred AUR package: ```yay -S zenith-git``` (will track the latest git revision)

### Homebrew

```bash
brew install zenith
```

### Cargo

```
cargo install --git https://github.com/bvaisvil/zenith.git
```

For NVIDIA GPU support, install with feature `nvidia`:

```
cargo install --features nvidia --git https://github.com/bvaisvil/zenith.git
```

## Building

### Prerequisites

Building requires rust version >= 1.89 and libclang development packages.

#### Rust:
Install from your preferred package manager or preferrably use [rustup.rs](https://rustup.rs/)

#### [Clang](https://clang.llvm.org/) development packages:
- Ubuntu/Debian:
`sudo apt-get install libclang-dev`
- CentOS/RHL/Fedora
`sudo [yum/dnf] install clang`

```
cd zenith
cargo build --release
```

For NVIDIA GPU support, build with feature `nvidia`:

```cargo build --release --features nvidia```

The minimum supported NVIDIA driver version is 418.56

There is also a Makefile that detects the presence of NVIDIA driver on the
current system and builds the appropriate flavor on Linux.

```make && sudo make install```

To choose the flavor yourself instead of relying on detection, use the `base`
target (no NVIDIA support) or the `nvidia` target:

```make base && sudo make install```

The NVIDIA library is loaded when zenith runs, so neither the driver nor a GPU is
needed to build with NVIDIA support.

The default installation path is `/usr/local` so `make install` requires root
privileges above. To install in a custom location use PREFIX like below:

```make && make install PREFIX=$HOME/zenith```

There is also an 'all' target in the Makefile that will build both the flavors on Linux,
if NVIDIA driver is detected, and 'make install' will then copy a wrapper 'zenith' script
that chooses the appropriate binary at runtime.

### Static build

The make file provides for building fully static versions on Linux against the musl C library.
It requires musl-gcc to be installed on the system. Install "musl-tools" package on debian/ubuntu
derivatives, "musl-gcc" on fedora and equivalent on other distributions from their standard repos.

Use the target "linux-static" to build it for the architecture of the current machine. This will
create a tarball containing the executable accompanied with file containing sha256 sum.

Static builds do not support NVIDIA GPUs, because a fully static executable cannot load the
NVIDIA library at runtime.

### Building deb package

The `debian` folder builds a package with NVIDIA support, which is used only if the NVIDIA
library is present at runtime. Building needs internet access to download the dependencies.

Install the build tools, then build an unsigned package in the directory above:

```bash
sudo apt install build-essential debhelper devscripts libclang-dev
sudo apt install cargo rustc
debuild -b -uc -us
```

If your distribution's Rust is older than 1.89, use [rustup.rs](https://rustup.rs/) instead of
the `cargo` and `rustc` packages. `-d` skips the check for those packages, and the other options
let the build find your toolchain:

```bash
debuild -d -ePATH -eRUSTUP_HOME="$HOME/.rustup" -b -uc -us
```

Clean up using "./debian/rules clean" rather than "make clean" to clear debian build files too.


## Usage

Running with no arguments starts zenith with the default visualizations for CPU, Disk, and Network and a refresh rate of 2000 ms (2 seconds). These can be changed with command line parameters:

```USAGE:
    zenith [FLAGS] [OPTIONS]

FLAGS:
        --disable-history    Disables history when flag is present
    -h, --help               Prints help information
    -V, --version            Prints version information

OPTIONS:
    -c, --cpu-height <INT>        Min Percent Height of CPU/Memory visualization. [default: 17]
        --db <STRING>             Database to use, if any. [default: zenith in the user cache directory, e.g. ~/.cache/zenith]
    -d, --disk-height <INT>       Min Percent Height of Disk visualization. [default: 17]
    -n, --net-height <INT>        Min Percent Height of Network visualization. [default: 17]
    -p, --process-height <INT>    Min Percent Height of Process Table. [default: 32]
    -r, --refresh-rate <INT>      Refresh rate in milliseconds. [default: 2000]
    -g, --graphics-height <INT>   Min Percent Height of Graphics Card visualization. [default: 17]
```

The graphics-height option only applies when NVIDIA GPU support has been enabled.

Don't want a section? Remove it by setting the height to 0. 

For example: ```zenith -c 0``` removes the CPU chart.

Up/down arrow keys move around the process table. Return (enter) will focus on a process.
Tab switches the active section. Active sections can be expanded (e) and minimized (m). 
+/- (or =/-) will zoom in / out all of the charts. Arrow keys (←/→) move forward/backward in time.
Back tick (`) resets the chart to current time and max zoom.
Using these options you can create the layout you want.

### Keys

Press `h` in zenith to show help.

| Key | Action |
| --- | --- |
| `h` | Toggle the help screen |
| `q` | Quit |
| `Tab` / `Shift`+`Tab` | Select the next / previous section |
| `e` / `m` | Expand / shrink the selected section |
| `i` or `F1` | Choose which sections are shown |
| `a` | Switch File Systems between activity and usage |
| `+` / `-` | Zoom charts in / out |
| `←` / `→` | Move back / forward in time |
| `` ` `` | Reset charts to the current time |

In the process table:

| Key | Action |
| --- | --- |
| `↑` / `↓` | Move one line |
| `PgUp` / `PgDown` | Move one screen |
| `Home` / `End` | Move to the top / bottom |
| `Enter` | Focus on the selected process |
| `,` / `.` | Change the sort column |
| `;` | Switch between ascending and descending |
| `/` | Filter processes (`Esc` to leave) |
| `p` | Toggle paths |
| `H` | Show or hide the threads of each process (Linux) |

## Built using these great crates

- [ratatui](https://github.com/ratatui/ratatui)
- [sysinfo](https://github.com/GuillaumeGomez/sysinfo)
- [nix](https://github.com/nix-rust/nix)
- [starship-battery](https://github.com/starship/rust-battery)
- [serde](https://github.com/serde-rs/serde)
- [gumdrop](https://github.com/murarth/gumdrop)
- [nvml-wrapper](https://github.com/rust-nvml/nvml-wrapper)
- [linux-taskstats-rs](https://github.com/kawamuray/linux-taskstats-rs)

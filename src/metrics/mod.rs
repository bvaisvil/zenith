/**
 * Copyright 2019-2026, Benjamin Vaisvil and the zenith contributors
 */
pub mod disk;
pub mod graphics;
pub mod histogram;
pub mod zprocess;

#[cfg(target_os = "macos")]
pub mod memory_mac;

use crate::metrics::disk::{get_device_name, IoMetrics, ZDisk};
use crate::metrics::graphics::device::{GraphicsDevice, GraphicsExt};
use crate::metrics::histogram::{HistogramKind, HistogramMap};
#[cfg(target_os = "macos")]
use crate::metrics::memory_mac::get_macos_memory_used;
use crate::metrics::zprocess::set_addl_task_info;
use crate::metrics::zprocess::ZProcess;
use crate::util::percent_of;

use nix::ifaddrs::getifaddrs;
use nix::net::if_::InterfaceFlags;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, SystemTime};

#[cfg(target_os = "linux")]
use linux_taskstats::{self, Client};

#[cfg(all(feature = "nvidia", target_os = "linux"))]
use nvml::error::NvmlError;
#[cfg(all(feature = "nvidia", target_os = "linux"))]
use nvml::{cuda_driver_version_major, cuda_driver_version_minor};

use std::fs;
use std::path::{Path, PathBuf};
use sysinfo::{Component, Components, Disk, Disks, Networks, System};
use uzers::{Users, UsersCache};

#[cfg(all(gpu, not(target_os = "linux")))]
#[derive(FromPrimitive, PartialEq, Copy, Clone)]
pub enum ProcessTableSortBy {
    Pid = 0,
    User = 1,
    Priority = 2,
    Nice = 3,
    Cpu = 4,
    MemPerc = 5,
    Mem = 6,
    Virt = 7,
    Status = 8,
    DiskRead = 9,
    DiskWrite = 10,
    Gpu = 11,
    FB = 12,
    Cmd = 13,
}

#[cfg(all(gpu, target_os = "linux"))]
#[derive(FromPrimitive, PartialEq, Copy, Clone)]
pub enum ProcessTableSortBy {
    Pid = 0,
    User = 1,
    Priority = 2,
    Nice = 3,
    Cpu = 4,
    MemPerc = 5,
    Mem = 6,
    Virt = 7,
    Status = 8,
    DiskRead = 9,
    DiskWrite = 10,
    IOWait = 11,
    Gpu = 12,
    FB = 13,
    Cmd = 14,
}

#[cfg(all(not(gpu), not(target_os = "linux")))]
#[derive(FromPrimitive, PartialEq, Copy, Clone)]
pub enum ProcessTableSortBy {
    Pid = 0,
    User = 1,
    Priority = 2,
    Nice = 3,
    Cpu = 4,
    MemPerc = 5,
    Mem = 6,
    Virt = 7,
    Status = 8,
    DiskRead = 9,
    DiskWrite = 10,
    Cmd = 11,
}

#[cfg(all(not(gpu), target_os = "linux"))]
#[derive(FromPrimitive, PartialEq, Copy, Clone)]
pub enum ProcessTableSortBy {
    Pid = 0,
    User = 1,
    Priority = 2,
    Nice = 3,
    Cpu = 4,
    MemPerc = 5,
    Mem = 6,
    Virt = 7,
    Status = 8,
    DiskRead = 9,
    DiskWrite = 10,
    IOWait = 11,
    Cmd = 12,
}

#[derive(PartialEq, Eq)]
pub enum ProcessTableSortOrder {
    Ascending = 0,
    Descending = 1,
}

pub trait DiskFreeSpaceExt {
    #[allow(dead_code)]
    fn get_perc_free_space(&self) -> f32;
}

impl DiskFreeSpaceExt for Disk {
    fn get_perc_free_space(&self) -> f32 {
        if self.total_space() < 1 {
            return 0.0;
        }
        percent_of(self.available_space(), self.total_space())
    }
}

pub struct NetworkInterface {
    pub name: String,
    pub ip: String,
}
#[allow(dead_code)]
pub struct Sensor {
    pub name: String,
    pub current_temp: f32,
    pub critical: f32,
    pub high: f32,
}

impl From<&Component> for Sensor {
    fn from(c: &Component) -> Sensor {
        Sensor {
            name: c.label().to_owned(),
            current_temp: c.temperature().unwrap_or(0.0),
            critical: c.critical().unwrap_or(0.0),
            high: c.max().unwrap_or(0.0),
        }
    }
}

fn get_max_pid() -> u64 {
    if cfg!(target_os = "macos") {
        99999
    } else if cfg!(target_os = "linux") {
        match fs::read(Path::new("/proc/sys/kernel/pid_max")) {
            Ok(data) => {
                let r = String::from_utf8_lossy(data.as_slice());
                r.trim().parse::<u64>().unwrap_or(32768)
            }
            Err(_) => 32768,
        }
    } else {
        32768
    }
}

fn get_max_pid_length() -> usize {
    format!("{:}", get_max_pid()).len()
}

#[derive(Default, Debug)]
pub struct ValAndPid<T> {
    pub val: T,
    pub pid: Option<u32>,
}
impl<T: PartialOrd> ValAndPid<T> {
    fn update(&mut self, new: T, pid: u32) {
        if new > self.val {
            self.val = new;
            self.pid = Some(pid);
        }
    }
}

#[derive(Default, Debug)]
pub struct Top {
    pub cum_cpu: ValAndPid<f64>,
    pub cpu: ValAndPid<f32>,
    pub mem: ValAndPid<u64>,
    pub virt: ValAndPid<u64>,
    pub read: ValAndPid<f64>,
    pub write: ValAndPid<f64>,
    #[cfg(target_os = "linux")]
    pub iowait: ValAndPid<f64>,
    #[cfg(gpu)]
    pub gpu: ValAndPid<u64>,
    #[cfg(gpu)]
    pub frame_buffer: ValAndPid<u64>,
}
impl Top {
    fn update(&mut self, zp: &ZProcess, tick_rate: &Duration) {
        self.cum_cpu.update(zp.cum_cpu_usage, zp.pid);
        self.cpu.update(zp.cpu_usage, zp.pid);
        self.mem.update(zp.memory, zp.pid);
        self.virt.update(zp.virtual_memory, zp.pid);
        self.read.update(zp.get_read_bytes_sec(tick_rate), zp.pid);
        self.write.update(zp.get_write_bytes_sec(tick_rate), zp.pid);
        #[cfg(target_os = "linux")]
        self.iowait.update(zp.get_io_wait(tick_rate), zp.pid);
        #[cfg(gpu)]
        self.gpu.update(zp.gpu_usage, zp.pid);
        #[cfg(gpu)]
        self.frame_buffer.update(zp.fb_utilization, zp.pid);
    }
}

fn os_label() -> String {
    let name = if cfg!(target_os = "macos") {
        "macOS".to_owned()
    } else {
        System::name().unwrap_or_else(|| "Linux".to_owned())
    };
    match System::os_version() {
        Some(version) => format!("{name} {version}"),
        None => name,
    }
}

#[allow(dead_code)]
pub struct CPUTimeApp {
    pub histogram_map: HistogramMap,
    pub cpu_utilization: u64,
    pub mem_utilization: u64,
    pub mem_total: u64,
    pub swap_utilization: u64,
    pub swap_total: u64,
    pub disks: HashMap<String, ZDisk>,
    pub disk_write: u64,
    pub disk_read: u64,
    pub cpus: Vec<(String, u64)>,
    pub components: Components,
    pub disks_cache: Disks,
    pub networks: Networks,
    pub system: System,
    pub net_in: u64,
    pub net_out: u64,
    pub processes: Vec<u32>,
    pub process_map: HashMap<u32, ZProcess>,
    pub user_cache: UsersCache,
    pub cum_cpu_process: Option<ZProcess>,
    pub top_pids: Top,
    pub frequency: u64,
    pub threads_total: usize,
    /// Show the userland threads of processes in the process table.
    pub show_threads: bool,
    pub psortby: ProcessTableSortBy,
    pub psortorder: ProcessTableSortOrder,
    pub os_version: String,
    pub arch: String,
    pub hostname: String,
    pub network_interfaces: Vec<NetworkInterface>,
    pub sensors: Vec<Sensor>,
    pub gfx_devices: Vec<GraphicsDevice>,
    pub processor_name: String,
    pub started: chrono::DateTime<chrono::Local>,
    pub selected_process: Option<Box<ZProcess>>,
    pub max_pid_len: usize,
    pub batteries: Vec<starship_battery::Battery>,
    pub uptime: Duration,
    #[cfg(all(target_os = "linux", feature = "nvidia"))]
    pub nvml: Option<nvml::Nvml>,
    #[cfg(all(target_os = "linux", feature = "nvidia"))]
    pub nvml_error: Option<NvmlError>,
    #[cfg(all(target_os = "linux", feature = "nvidia"))]
    pub nvml_driver_version: Option<String>,
    #[cfg(all(target_os = "linux", feature = "nvidia"))]
    pub nvml_version: Option<String>,
    #[cfg(all(target_os = "linux", feature = "nvidia"))]
    pub nvml_cuda_version: Option<String>,
    #[cfg(target_os = "linux")]
    pub netlink_client: Option<Client>,
}

impl CPUTimeApp {
    pub fn new(tick: Duration, db: Option<PathBuf>) -> CPUTimeApp {
        debug!("Create Histogram Map");
        let histogram_map = HistogramMap::new(Duration::from_secs(60 * 60 * 24), tick, db);
        #[cfg(all(target_os = "linux", feature = "nvidia"))]
        let mut ne = None;
        #[cfg(all(target_os = "linux", feature = "nvidia"))]
        let mut nvml_cuda_version = None;
        #[cfg(all(target_os = "linux", feature = "nvidia"))]
        let mut nvml_version = None;
        #[cfg(all(target_os = "linux", feature = "nvidia"))]
        let mut nvml_driver_version = None;
        #[cfg(all(target_os = "linux", feature = "nvidia"))]
        let nvml = match nvml::Nvml::init() {
            Ok(n) => {
                nvml_driver_version = match n.sys_driver_version() {
                    Ok(v) => Some(v),
                    Err(_) => None,
                };
                nvml_version = match n.sys_nvml_version() {
                    Ok(v) => Some(v),
                    Err(_) => None,
                };
                nvml_cuda_version = match n.sys_cuda_driver_version() {
                    Ok(v) => Some(format!(
                        "{:}.{:}",
                        cuda_driver_version_major(v),
                        cuda_driver_version_minor(v)
                    )),
                    Err(_) => None,
                };
                Some(n)
            }
            Err(e) => {
                ne = Some(e);
                None
            }
        };
        let mut s = CPUTimeApp {
            histogram_map,
            cpus: vec![],
            system: System::new_all(),
            components: Components::new_with_refreshed_list(),
            disks_cache: Disks::new_with_refreshed_list(),
            networks: Networks::new_with_refreshed_list(),
            cpu_utilization: 0,
            mem_utilization: 0,
            mem_total: 0,
            swap_total: 0,
            swap_utilization: 0,
            disks: HashMap::with_capacity(10),
            net_in: 0,
            net_out: 0,
            processes: Vec::with_capacity(400),
            process_map: HashMap::with_capacity(400),
            user_cache: UsersCache::new(),
            cum_cpu_process: None,
            frequency: 0,
            threads_total: 0,
            show_threads: false,
            disk_read: 0,
            disk_write: 0,
            psortby: ProcessTableSortBy::Cpu,
            psortorder: ProcessTableSortOrder::Descending,
            os_version: String::from(""),
            arch: String::from(""),
            hostname: String::from(""),
            network_interfaces: vec![],
            sensors: vec![],
            processor_name: String::from(""),
            started: chrono::Local::now(),
            selected_process: None,
            max_pid_len: get_max_pid_length(),
            batteries: vec![],
            top_pids: Top::default(),
            uptime: Duration::from_secs(0),
            gfx_devices: vec![],

            #[cfg(all(target_os = "linux", feature = "nvidia"))]
            nvml,
            #[cfg(all(target_os = "linux", feature = "nvidia"))]
            nvml_error: ne,
            #[cfg(all(target_os = "linux", feature = "nvidia"))]
            nvml_driver_version,
            #[cfg(all(target_os = "linux", feature = "nvidia"))]
            nvml_version,
            #[cfg(all(target_os = "linux", feature = "nvidia"))]
            nvml_cuda_version,
            #[cfg(target_os = "linux")]
            netlink_client: match Client::open() {
                Ok(c) => Some(c),
                Err(_) => {
                    debug!("Couldn't open netlink client.");
                    None
                }
            },
        };
        debug!("Initial Metrics Update");
        s.system.refresh_all();
        s.system.refresh_all(); // apparently multiple refreshes are necessary to fill in all values.
        s
    }

    fn get_platform(&mut self) {
        debug!("Updating Platform");
        self.arch = System::cpu_arch();
        self.hostname = System::host_name().unwrap_or_else(|| "unknown".to_owned());
        self.os_version = os_label();
    }

    fn get_uptime(&mut self) {
        self.uptime = Duration::from_secs(System::uptime());
    }

    fn get_batteries(&mut self) {
        debug!("Updating Batteries.");
        let manager = starship_battery::Manager::new().expect("Couldn't create battery manager");
        self.batteries = manager
            .batteries()
            .expect("Couldn't get batteries")
            .filter_map(|res| res.ok())
            .collect();
    }

    fn get_nics(&mut self) {
        debug!("Updating Network Interfaces");
        self.network_interfaces.clear();
        let interfaces = match getifaddrs() {
            Ok(interfaces) => interfaces,
            Err(e) => {
                debug!("Couldn't get network interfaces: {e}");
                return;
            }
        };
        for interface in interfaces {
            let name = interface.interface_name;
            if !interface.flags.contains(InterfaceFlags::IFF_UP)
                || interface.flags.contains(InterfaceFlags::IFF_LOOPBACK)
                || name.starts_with("utun")
                || name.starts_with("awd")
                || name.starts_with("ham")
            {
                continue;
            }
            // one entry per address, so skip the IPv6 and MAC address ones
            let address = interface.address.as_ref();
            if let Some(ipv4) = address.and_then(|a| a.as_sockaddr_in()) {
                self.network_interfaces.push(NetworkInterface {
                    name,
                    ip: ipv4.ip().to_string(),
                });
            }
        }
    }

    fn update_sensors(&mut self) {
        self.sensors.clear();
        self.components.refresh(false);
        for t in self.components.iter() {
            if cfg!(target_os = "linux") {
                if t.label().contains("Package id") {
                    debug!("{:?}", t);
                    self.sensors.push(Sensor::from(t));
                }
            } else if cfg!(target_os = "macos") && t.label().contains("CPU") {
                self.sensors.push(Sensor::from(t));
            }
        }
    }

    pub fn select_process(&mut self, highlighted_process: Option<Box<ZProcess>>) {
        debug!("Selected Process.");
        self.selected_process = highlighted_process;
    }

    fn update_process_list(&mut self, keep_order: bool) {
        debug!("Updating Process List");
        let process_list = self.system.processes();
        #[cfg(target_os = "linux")]
        let client = &self.netlink_client;
        let mut current_pids: HashSet<u32> = HashSet::with_capacity(process_list.len());

        let mut top = Top::default();
        top.cum_cpu.val = match &self.cum_cpu_process {
            Some(p) => p.cum_cpu_usage,
            None => 0.0,
        };

        self.threads_total = 0;
        let show_threads = self.show_threads;

        for (pid, process) in process_list {
            if let Some(zp) = self.process_map.get_mut(&pid.as_u32()) {
                if zp.start_time == process.start_time() {
                    let disk_usage = process.disk_usage();
                    // check for PID reuse
                    zp.memory = process.memory();
                    zp.cpu_usage = process.cpu_usage();
                    zp.cum_cpu_usage += zp.cpu_usage as f64;
                    zp.status = process.status();
                    zp.virtual_memory = process.virtual_memory();
                    // a thread reports the thread count of its whole process
                    if !zp.is_thread {
                        self.threads_total += zp.threads_total as usize;
                    }
                    zp.prev_read_bytes = zp.read_bytes;
                    zp.prev_write_bytes = zp.write_bytes;
                    zp.read_bytes = disk_usage.total_read_bytes;
                    zp.write_bytes = disk_usage.total_written_bytes;
                    zp.last_updated = SystemTime::now();
                    #[cfg(target_os = "linux")]
                    zp.update_delay(client);

                    set_addl_task_info(zp);

                    // Update peak values
                    zp.peak_cpu_usage = zp.peak_cpu_usage.max(zp.cpu_usage);
                    zp.peak_memory = zp.peak_memory.max(zp.memory);
                    let read_rate = zp.get_read_bytes_sec(&self.histogram_map.tick);
                    let write_rate = zp.get_write_bytes_sec(&self.histogram_map.tick);
                    zp.peak_read_bytes_sec = zp.peak_read_bytes_sec.max(read_rate);
                    zp.peak_write_bytes_sec = zp.peak_write_bytes_sec.max(write_rate);
                    zp.peak_gpu_usage = zp.peak_gpu_usage.max(zp.gpu_usage);
                    zp.peak_fb_utilization = zp.peak_fb_utilization.max(zp.fb_utilization);

                    if show_threads || !zp.is_thread {
                        top.update(zp, &self.histogram_map.tick);
                    }
                } else {
                    let uid = process.user_id().map(|uid| **uid).unwrap_or(0);
                    let user_name = self
                        .user_cache
                        .get_user_by_uid(uid)
                        .map(|user| user.name().to_string_lossy().to_string())
                        .unwrap_or(format!("{:}", uid));
                    let zprocess = ZProcess::from_user_and_process(user_name, process);
                    if !zprocess.is_thread {
                        self.threads_total += zprocess.threads_total as usize;
                    }

                    if show_threads || !zprocess.is_thread {
                        top.update(zp, &self.histogram_map.tick);
                    }

                    self.process_map.insert(zprocess.pid, zprocess);
                }
            } else {
                let uid = process.user_id().map(|uid| **uid).unwrap_or(0);
                let user_name = self
                    .user_cache
                    .get_user_by_uid(uid)
                    .map(|user| user.name().to_string_lossy().to_string())
                    .unwrap_or(format!("{:}", uid));
                #[allow(unused_mut)]
                let mut zprocess = ZProcess::from_user_and_process(user_name, process);
                #[cfg(target_os = "linux")]
                zprocess.update_delay(client);

                if !zprocess.is_thread {
                    self.threads_total += zprocess.threads_total as usize;
                }

                if show_threads || !zprocess.is_thread {
                    top.update(&zprocess, &self.histogram_map.tick);
                }

                self.process_map.insert(zprocess.pid, zprocess);
            }
            current_pids.insert(pid.as_u32());
        }

        let process_map = &self.process_map;
        let shown = |pid: &u32| show_threads || process_map.get(pid).is_some_and(|p| !p.is_thread);
        if keep_order {
            self.processes
                .retain(|pid| current_pids.contains(pid) && shown(pid));
        } else {
            self.processes = current_pids
                .iter()
                .filter(|pid| shown(pid))
                .cloned()
                .collect();
        }

        // remove pids that are gone
        self.process_map.retain(|&k, _| current_pids.contains(&k));

        //set top cumulative process if we've changed it.
        if let Some(p) = top.cum_cpu.pid {
            if let Some(p) = self.process_map.get(&p) {
                self.cum_cpu_process = Some(p.clone())
            }
        } else if let Some(p) = &mut self.cum_cpu_process {
            if let Some(cp) = self.process_map.get(&p.pid) {
                if cp.start_time == p.start_time {
                    self.cum_cpu_process = Some(cp.clone());
                } else {
                    p.set_end_time();
                }
            } else {
                // our cumulative winner is dead
                p.set_end_time();
            }
        }

        self.top_pids = top;

        // update selected process
        if let Some(p) = self.selected_process.as_mut() {
            let pid = &p.pid;
            if let Some(proc) = self.process_map.get(pid) {
                self.selected_process = Some(Box::new(proc.clone()));
            } else {
                p.set_end_time();
            }
        }

        if !keep_order {
            self.sort_process_table();
        }
    }

    /// Shows or hides the userland threads of processes in the process table.
    pub fn set_show_threads(&mut self, show_threads: bool) {
        self.show_threads = show_threads;
        self.processes = self
            .process_map
            .values()
            .filter(|p| show_threads || !p.is_thread)
            .map(|p| p.pid)
            .collect();
        self.sort_process_table();
    }

    pub fn sort_process_table(&mut self) {
        debug!("Sorting Process Table");
        let pm = &self.process_map;
        let sorter = ZProcess::field_comparator(self.psortby);
        let sortorder = &self.psortorder;
        let tick = self.histogram_map.tick;
        self.processes.sort_by(|a, b| {
            let pa = pm.get(a).expect("Error in sorting the process table.");
            let pb = pm.get(b).expect("Error in sorting the process table.");

            let ord = sorter(pa, pb, &tick);
            match sortorder {
                ProcessTableSortOrder::Ascending => ord,
                ProcessTableSortOrder::Descending => ord.reverse(),
            }
        });
    }

    fn update_frequency(&mut self) {
        // if we don't do this some, bogomips will be returned
        if cfg!(all(
            target_os = "linux",
            any(target_arch = "arm", target_arch = "aarch64")
        )) && !Path::new("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq").exists()
        {
            return;
        }
        let cpus = self.system.cpus();
        if !cpus.is_empty() {
            self.frequency = cpus.iter().map(|c| c.frequency()).sum::<u64>() / cpus.len() as u64;
        }
    }

    fn update_disk(&mut self) {
        debug!("Updating Disks");

        static IGNORED_FILE_SYSTEMS: &[&[u8]] = &[
            b"sysfs",
            b"proc",
            b"tmpfs",
            b"cgroup",
            b"cgroup2",
            b"pstore",
            b"squashfs",
            b"iso9660",
        ];

        self.disks_cache.refresh(true);
        let mut updated: HashMap<String, bool> = HashMap::with_capacity(self.disks.len());
        for k in self.disks.keys() {
            if k == "Total" {
                continue;
            }
            updated.insert(k.to_string(), false);
        }

        let mut total_available = 0;
        let mut total_space = 0;

        for d in self.disks_cache.list().iter() {
            let name = d.name().to_string_lossy();
            let mp = d.mount_point().to_string_lossy();
            if cfg!(target_os = "linux") {
                let fs = d.file_system();
                if IGNORED_FILE_SYSTEMS
                    .iter()
                    .any(|ignored| &fs.as_encoded_bytes() == ignored)
                {
                    continue;
                }
                if mp.starts_with("/sys")
                    || mp.starts_with("/proc")
                    || mp.starts_with("/run")
                    || mp.starts_with("/dev")
                    || name.starts_with("shm")
                    || name.starts_with("sunrpc")
                {
                    continue;
                }
            }
            let name = get_device_name(d.name());
            let zd = self.disks.entry(name).or_insert(ZDisk::from_disk(d));
            zd.size_bytes = d.total_space();
            zd.available_bytes = d.available_space();
            zd.update_io(d.usage());
            total_available += zd.available_bytes;
            total_space += zd.size_bytes;
            updated.insert(zd.name.to_string(), true);
            self.histogram_map.add_value_to(
                &HistogramKind::FileSystemUsedSpace(zd.name.to_string()),
                zd.get_used_bytes(),
            );
        }
        for (k, v) in updated.iter() {
            if !v {
                self.disks.remove(k);
            }
        }

        self.disk_read = self
            .process_map
            .values()
            .map(|p| p.get_read_bytes_sec(&self.histogram_map.tick) as u64)
            .sum();
        self.disk_write = self
            .process_map
            .values()
            .map(|p| p.get_write_bytes_sec(&self.histogram_map.tick) as u64)
            .sum();

        let mut previous_io = IoMetrics {
            read_bytes: 0,
            write_bytes: 0,
        };
        let mut current_io = IoMetrics {
            read_bytes: 0,
            write_bytes: 0,
        };

        #[cfg(target_os = "linux")]
        for d in self.disks.values() {
            if d.mount_point.to_string_lossy() != "Total" {
                previous_io += d.previous_io;
                current_io += d.current_io;
            }
        }
        #[cfg(not(target_os = "linux"))]
        for p in self.process_map.values() {
            previous_io.read_bytes += p.prev_read_bytes;
            previous_io.write_bytes += p.prev_write_bytes;
            current_io.read_bytes += p.read_bytes;
            current_io.write_bytes += p.write_bytes;
        }

        self.update_disk_histograms(total_available, total_space, previous_io, current_io);
    }

    pub fn update_disk_histograms(
        &mut self,
        total_available: u64,
        total_space: u64,
        previous_io: IoMetrics,
        current_io: IoMetrics,
    ) {
        let overall = self
            .disks
            .entry("Total".to_string())
            .or_insert(ZDisk::new_total());
        overall.available_bytes = total_available;
        overall.size_bytes = total_space;
        overall.previous_io = previous_io;
        overall.current_io = current_io;
        self.histogram_map.add_value_to(
            &HistogramKind::FileSystemUsedSpace(overall.name.to_string()),
            overall.get_used_bytes(),
        );

        for disk in self.disks.values() {
            self.histogram_map.add_value_to(
                &HistogramKind::IoRead(disk.name.to_string()),
                disk.get_read_bytes_sec(&self.histogram_map.tick) as u64,
            );
            self.histogram_map.add_value_to(
                &HistogramKind::IoWrite(disk.name.to_string()),
                disk.get_write_bytes_sec(&self.histogram_map.tick) as u64,
            );
        }
    }

    pub fn update_cpu(&mut self) {
        debug!("Updating CPU");
        let procs = self.system.cpus();
        let mut usage: f32 = 0.0;
        self.cpus.clear();
        let mut usagev: Vec<f32> = vec![];
        for (i, p) in procs.iter().enumerate() {
            if i == 0 {
                self.processor_name = p.name().to_owned();
            }
            let mut u = p.cpu_usage();
            if u.is_nan() {
                u = 0.0;
            }
            self.cpus.push((format!("{}", i + 1), u as u64));
            usage += u;
            usagev.push(u);
        }
        if procs.is_empty() {
            self.cpu_utilization = 0;
        } else {
            usage /= procs.len() as f32;
            self.cpu_utilization = usage as u64;
        }
        self.histogram_map
            .add_value_to(&HistogramKind::Cpu, self.cpu_utilization);
    }

    pub fn update_networks(&mut self) {
        let mut net_in = 0;
        let mut net_out = 0;
        self.networks.refresh(false);
        for (_iface, data) in self.networks.iter() {
            debug!("iface: {}", _iface);
            // local traffic never reaches the network
            if data.ip_networks().iter().any(|ip| ip.addr.is_loopback()) {
                continue;
            }
            net_in += data.received();
            net_out += data.transmitted();
        }
        self.net_in = net_in;
        self.net_out = net_out;
        self.histogram_map
            .add_value_to(&HistogramKind::NetRx, self.net_in);
        self.histogram_map
            .add_value_to(&HistogramKind::NetTx, self.net_out);
    }

    pub fn update(&mut self, keep_order: bool) {
        debug!("Updating Metrics");
        self.system.refresh_all();
        self.update_cpu();
        self.update_sensors();

        #[cfg(target_os = "macos")]
        {
            self.mem_utilization = get_macos_memory_used().unwrap_or(0);
        }
        #[cfg(not(target_os = "macos"))]
        {
            self.mem_utilization = self.system.used_memory();
        }
        self.mem_total = self.system.total_memory();

        let mem = percent_of(self.mem_utilization, self.mem_total) as u64;

        self.histogram_map.add_value_to(&HistogramKind::Mem, mem);

        self.swap_utilization = self.system.used_swap();
        self.swap_total = self.system.total_swap();

        self.update_networks();
        self.update_process_list(keep_order);
        self.update_frequency();
        self.update_disk();
        self.get_platform();
        self.get_nics();
        self.get_batteries();
        self.get_uptime();
        self.update_gfx_devices();
        self.update_gpu_utilization();
        debug!("Updated Metrics for {} processes.", self.processes.len());
    }

    pub async fn save_state(&mut self) {
        self.histogram_map.save_histograms();
    }

    pub fn writes_db_store(&self) -> bool {
        self.histogram_map.writes_db_store()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};
    use std::sync::mpsc;

    /// Thread id of the calling thread, read from `/proc/thread-self` (`<pid>/task/<tid>`).
    #[cfg(target_os = "linux")]
    fn current_tid() -> u32 {
        let link = fs::read_link("/proc/thread-self").expect("read /proc/thread-self");
        link.file_name()
            .and_then(|tid| tid.to_str())
            .and_then(|tid| tid.parse().ok())
            .expect("thread id in /proc/thread-self")
    }

    #[test]
    fn threads_total_counts_each_process_once() {
        // a second thread, so this process has more than one
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let worker = std::thread::spawn(move || {
            let _ = stop_rx.recv();
        });
        let pid = std::process::id();

        let mut app = CPUTimeApp::new(Duration::from_secs(1), None);
        app.update(false);

        let process = app.process_map.get(&pid).expect("test process");
        assert!(process.threads_total >= 2);
        assert!(app.threads_total >= process.threads_total as usize);

        let per_process: usize = app
            .process_map
            .values()
            .filter(|p| !p.is_thread)
            .map(|p| p.threads_total as usize)
            .sum();
        assert_eq!(app.threads_total, per_process);

        // On Linux every thread is also an entry, and it reports the thread
        // count of its whole process, so counting it too would add that again.
        #[cfg(target_os = "linux")]
        {
            let all_entries: usize = app
                .process_map
                .values()
                .map(|p| p.threads_total as usize)
                .sum();
            assert!(all_entries > app.threads_total);
        }

        stop_tx.send(()).expect("stop worker");
        worker.join().expect("join worker");
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn process_table_hides_threads_unless_shown() {
        let (tid_tx, tid_rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let worker = std::thread::spawn(move || {
            tid_tx.send(current_tid()).expect("send thread id");
            let _ = stop_rx.recv();
        });
        let tid = tid_rx.recv().expect("receive thread id");
        let pid = std::process::id();

        let mut app = CPUTimeApp::new(Duration::from_secs(1), None);
        app.update(false);

        assert!(app.process_map.get(&tid).is_some_and(|p| p.is_thread));
        assert!(app.process_map.get(&pid).is_some_and(|p| !p.is_thread));
        assert!(app.processes.contains(&pid));
        assert!(!app.processes.contains(&tid));

        app.set_show_threads(true);
        assert!(app.processes.contains(&pid));
        assert!(app.processes.contains(&tid));

        app.update(true);
        assert!(app.processes.contains(&tid));

        app.set_show_threads(false);
        assert!(!app.processes.contains(&tid));
        app.update(false);
        assert!(!app.processes.contains(&tid));

        stop_tx.send(()).expect("stop worker");
        worker.join().expect("join worker");
    }

    #[test]
    fn network_usage_ignores_loopback() {
        // far more than the other interfaces move while the test runs
        const SENT: usize = 256 * 1024 * 1024;

        let mut app = CPUTimeApp::new(Duration::from_secs(1), None);
        app.update_networks();

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind to loopback");
        let address = listener.local_addr().expect("get listener address");
        let sender = std::thread::spawn(move || {
            let mut stream = TcpStream::connect(address).expect("connect over loopback");
            let chunk = vec![0; 1024 * 1024];
            for _ in 0..SENT / chunk.len() {
                stream.write_all(&chunk).expect("send over loopback");
            }
        });
        let (mut stream, _) = listener.accept().expect("accept connection");
        let received = std::io::copy(&mut stream, &mut std::io::sink()).expect("receive data");
        sender.join().expect("join sender");
        assert_eq!(received, SENT as u64);

        app.update_networks();
        assert!(app.net_in < received, "net_in: {}", app.net_in);
        assert!(app.net_out < received, "net_out: {}", app.net_out);
    }
}

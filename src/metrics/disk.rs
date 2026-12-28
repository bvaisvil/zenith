/*!
 * Copyright 2019-2026, Benjamin Vaisvil and the zenith contributors
 */

use crate::util::percent_of;
use std::ffi::OsStr;
use std::fs::{canonicalize, read_link};
use std::ops;
use std::path::PathBuf;
use std::time::Duration;
use sysinfo::{Disk, DiskUsage};

#[derive(PartialEq, Copy, Clone, Debug)]
pub struct IoMetrics {
    pub read_bytes: u64,
    pub write_bytes: u64,
}

impl ops::AddAssign<IoMetrics> for IoMetrics {
    fn add_assign(&mut self, rhs: IoMetrics) {
        *self = IoMetrics {
            read_bytes: self.read_bytes + rhs.read_bytes,
            write_bytes: self.write_bytes + rhs.write_bytes,
        }
    }
}

#[derive(PartialEq, Clone, Debug)]
pub struct ZDisk {
    pub mount_point: PathBuf,
    pub available_bytes: u64,
    pub size_bytes: u64,
    pub name: String,
    pub file_system: String,
    pub previous_io: IoMetrics,
    pub current_io: IoMetrics,
}

impl ZDisk {
    pub fn new_total() -> ZDisk {
        let mut mock_mp = PathBuf::new();
        mock_mp.push("Total");
        ZDisk {
            mount_point: mock_mp,
            available_bytes: 0,
            size_bytes: 0,
            name: "Total".to_string(),
            file_system: "Total".to_string(),
            previous_io: IoMetrics {
                read_bytes: 0,
                write_bytes: 0,
            },
            current_io: IoMetrics {
                read_bytes: 0,
                write_bytes: 0,
            },
        }
    }

    pub fn from_disk(d: &Disk) -> ZDisk {
        ZDisk {
            mount_point: d.mount_point().to_path_buf(),
            available_bytes: d.available_space(),
            size_bytes: d.total_space(),
            name: get_device_name(d.name()),
            file_system: d.file_system().to_string_lossy().into_owned(),
            previous_io: IoMetrics {
                read_bytes: 0,
                write_bytes: 0,
            },
            current_io: IoMetrics {
                read_bytes: 0,
                write_bytes: 0,
            },
        }
    }

    /// Safe to call more than once per refresh: the same disk can be listed twice
    pub fn update_io(&mut self, usage: DiskUsage) {
        self.current_io = IoMetrics {
            read_bytes: usage.total_read_bytes,
            write_bytes: usage.total_written_bytes,
        };
        self.previous_io = IoMetrics {
            read_bytes: usage.total_read_bytes - usage.read_bytes,
            write_bytes: usage.total_written_bytes - usage.written_bytes,
        };
        // first reading: sysinfo reports everything since boot, so don't show it as a spike
        if self.previous_io.read_bytes == 0 && self.previous_io.write_bytes == 0 {
            self.previous_io = self.current_io;
        }
    }

    pub fn get_perc_free_space(&self) -> f32 {
        if self.size_bytes < 1 {
            return 0.0;
        }
        percent_of(self.available_bytes, self.size_bytes)
    }

    pub fn get_used_bytes(&self) -> u64 {
        self.size_bytes.saturating_sub(self.available_bytes)
    }

    pub fn get_read_bytes_sec(&self, tick_rate: &Duration) -> f64 {
        (self.current_io.read_bytes - self.previous_io.read_bytes) as f64 / tick_rate.as_secs_f64()
    }

    pub fn get_write_bytes_sec(&self, tick_rate: &Duration) -> f64 {
        (self.current_io.write_bytes - self.previous_io.write_bytes) as f64
            / tick_rate.as_secs_f64()
    }

    pub fn get_perc_used_space(&self) -> f32 {
        if self.size_bytes < 1 {
            0.0
        } else {
            percent_of(self.get_used_bytes(), self.size_bytes)
        }
    }
}

pub fn get_device_name(dev: &OsStr) -> String {
    // adapted from https://github.com/ClementTsang/bottom/blob/master/src/app/data_harvester/disks/heim/linux.rs
    if let Ok(path) = read_link(dev) {
        if path.is_absolute() {
            path.to_string_lossy().to_string()
        } else {
            let mut np = PathBuf::new();
            np.push(dev);
            np.pop();
            np.push(path);
            if let Ok(cp) = canonicalize(np) {
                cp.to_string_lossy().to_string()
            } else {
                dev.to_string_lossy().to_string()
            }
        }
    } else {
        dev.to_string_lossy().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn test_zdisk_get_perc_free_space_zero_size() {
        let disk = ZDisk::new_total();
        assert_eq!(disk.get_perc_free_space(), 0.0);
    }

    #[test]
    fn test_zdisk_get_perc_free_space_normal() {
        let mut disk = ZDisk::new_total();
        disk.size_bytes = 1000;
        disk.available_bytes = 500;

        assert_eq!(disk.get_perc_free_space(), 50.0);
    }

    #[test]
    fn test_zdisk_get_perc_free_space_full() {
        let mut disk = ZDisk::new_total();
        disk.size_bytes = 1000;
        disk.available_bytes = 0;

        assert_eq!(disk.get_perc_free_space(), 0.0);
    }

    #[test]
    fn test_zdisk_get_perc_free_space_empty() {
        let mut disk = ZDisk::new_total();
        disk.size_bytes = 1000;
        disk.available_bytes = 1000;

        assert_eq!(disk.get_perc_free_space(), 100.0);
    }

    #[test]
    fn test_zdisk_get_used_bytes() {
        let mut disk = ZDisk::new_total();
        disk.size_bytes = 1000;
        disk.available_bytes = 300;

        assert_eq!(disk.get_used_bytes(), 700);
    }

    #[test]
    fn test_zdisk_get_used_bytes_underflow() {
        let mut disk = ZDisk::new_total();
        disk.size_bytes = 100;
        disk.available_bytes = 200; // More available than size (edge case)

        // saturating_sub should return 0
        assert_eq!(disk.get_used_bytes(), 0);
    }

    #[test]
    fn test_zdisk_get_perc_used_space_zero_size() {
        let disk = ZDisk::new_total();
        assert_eq!(disk.get_perc_used_space(), 0.0);
    }

    #[test]
    fn test_zdisk_get_perc_used_space_normal() {
        let mut disk = ZDisk::new_total();
        disk.size_bytes = 1000;
        disk.available_bytes = 300;

        // used = 700, 700/1000 * 100 = 70%
        assert!((disk.get_perc_used_space() - 70.0).abs() < 0.01);
    }

    #[test]
    fn test_zdisk_get_read_bytes_sec() {
        let mut disk = ZDisk::new_total();
        disk.previous_io = IoMetrics {
            read_bytes: 100,
            write_bytes: 50,
        };
        disk.current_io = IoMetrics {
            read_bytes: 600,
            write_bytes: 150,
        };

        let tick = Duration::from_secs(1);
        assert_eq!(disk.get_read_bytes_sec(&tick), 500.0);
    }

    #[test]
    fn test_zdisk_get_read_bytes_sec_different_tick() {
        let mut disk = ZDisk::new_total();
        disk.previous_io = IoMetrics {
            read_bytes: 100,
            write_bytes: 50,
        };
        disk.current_io = IoMetrics {
            read_bytes: 600,
            write_bytes: 150,
        };

        let tick = Duration::from_secs(2);
        assert_eq!(disk.get_read_bytes_sec(&tick), 250.0);
    }

    #[test]
    fn test_zdisk_get_write_bytes_sec() {
        let mut disk = ZDisk::new_total();
        disk.previous_io = IoMetrics {
            read_bytes: 100,
            write_bytes: 50,
        };
        disk.current_io = IoMetrics {
            read_bytes: 600,
            write_bytes: 150,
        };

        let tick = Duration::from_secs(1);
        assert_eq!(disk.get_write_bytes_sec(&tick), 100.0);
    }

    #[test]
    fn test_zdisk_get_write_bytes_sec_different_tick() {
        let mut disk = ZDisk::new_total();
        disk.previous_io = IoMetrics {
            read_bytes: 100,
            write_bytes: 100,
        };
        disk.current_io = IoMetrics {
            read_bytes: 600,
            write_bytes: 500,
        };

        let tick = Duration::from_millis(500);
        // (500 - 100) / 0.5 = 800
        assert_eq!(disk.get_write_bytes_sec(&tick), 800.0);
    }

    // Tests for get_device_name
    #[test]
    fn test_get_device_name_simple() {
        use std::ffi::OsStr;
        let name = get_device_name(OsStr::new("/dev/sda1"));
        // Since /dev/sda1 is not a symlink in test environment, it returns as-is
        assert!(name.contains("sda1") || name.contains("/dev/"));
    }

    #[test]
    fn test_get_device_name_non_existent() {
        use std::ffi::OsStr;
        let name = get_device_name(OsStr::new("/nonexistent/path/device"));
        assert_eq!(name, "/nonexistent/path/device");
    }

    #[test]
    fn test_get_device_name_empty() {
        use std::ffi::OsStr;
        let name = get_device_name(OsStr::new(""));
        assert_eq!(name, "");
    }

    // Tests for ZDisk io operations
    #[test]
    fn test_zdisk_io_metrics_zero() {
        let disk = ZDisk::new_total();
        let tick = Duration::from_secs(1);

        assert_eq!(disk.get_read_bytes_sec(&tick), 0.0);
        assert_eq!(disk.get_write_bytes_sec(&tick), 0.0);
    }

    #[test]
    fn test_zdisk_large_io_values() {
        let mut disk = ZDisk::new_total();
        disk.previous_io = IoMetrics {
            read_bytes: 0,
            write_bytes: 0,
        };
        disk.current_io = IoMetrics {
            read_bytes: 1_000_000_000, // 1 GB
            write_bytes: 500_000_000,  // 500 MB
        };

        let tick = Duration::from_secs(1);
        assert_eq!(disk.get_read_bytes_sec(&tick), 1_000_000_000.0);
        assert_eq!(disk.get_write_bytes_sec(&tick), 500_000_000.0);
    }

    // Tests for ZDisk update_io
    fn usage(total_read: u64, read: u64, total_written: u64, written: u64) -> DiskUsage {
        DiskUsage {
            total_read_bytes: total_read,
            read_bytes: read,
            total_written_bytes: total_written,
            written_bytes: written,
        }
    }

    #[test]
    fn test_update_io_first_reading_is_not_a_spike() {
        let mut disk = ZDisk::new_total();
        disk.update_io(usage(5000, 5000, 9000, 9000));

        let tick = Duration::from_secs(1);
        assert_eq!(disk.get_read_bytes_sec(&tick), 0.0);
        assert_eq!(disk.get_write_bytes_sec(&tick), 0.0);
    }

    #[test]
    fn test_update_io_same_disk_listed_twice() {
        let mut disk = ZDisk::new_total();
        disk.update_io(usage(5000, 100, 9000, 200));
        disk.update_io(usage(5000, 100, 9000, 200));

        let tick = Duration::from_secs(1);
        assert_eq!(disk.get_read_bytes_sec(&tick), 100.0);
        assert_eq!(disk.get_write_bytes_sec(&tick), 200.0);
    }

    // Only Linux code uses +=, so without this test a macOS build wouldn't notice it missing
    #[test]
    fn test_io_metrics_add_assign() {
        let mut total = IoMetrics {
            read_bytes: 1,
            write_bytes: 2,
        };
        total += IoMetrics {
            read_bytes: 10,
            write_bytes: 20,
        };

        assert_eq!(total.read_bytes, 11);
        assert_eq!(total.write_bytes, 22);
    }
}

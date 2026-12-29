/*!
 * Copyright 2019-2026, Benjamin Vaisvil and the zenith contributors
 */

use crate::restore_terminal;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde_derive::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::HashMap;
use std::fs;
use std::io::prelude::*;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::exit;
use std::time::{Duration, SystemTime};

const ONE_WEEK: u64 = 60 * 60 * 24 * 7;
const DB_ERROR: &str = "Couldn't open database.";
const DSER_ERROR: &str = "Couldn't deserialize object";
const SER_ERROR: &str = "Couldn't serialize object";

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Histogram<'a> {
    data: Cow<'a, [u64]>,
}

impl Histogram<'_> {
    fn new(size: usize) -> Self {
        Histogram {
            data: vec![0; size].into(),
        }
    }

    pub fn data(&self) -> &[u64] {
        self.data.as_ref()
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Eq, PartialEq, Hash)]
pub enum HistogramKind {
    Cpu,
    Mem,
    NetTx,
    NetRx,
    IoRead(String),
    IoWrite(String),
    GpuUse(String),
    GpuMem(String),
    FileSystemUsedSpace(String),
}
#[derive(Clone, Copy)]
pub struct View {
    pub zoom_factor: u32,
    pub update_number: u32,
    pub width: usize,
    pub offset: usize,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct HistogramMap {
    map: HashMap<HistogramKind, Histogram<'static>>,
    duration: Duration,
    pub tick: Duration,
    db: Option<PathBuf>,
    previous_stop: Option<SystemTime>,
}

macro_rules! exit_with_message {
    ($msg:expr, $code:expr) => {
        restore_terminal();
        println!("{}", $msg);
        exit($code);
    };
}

pub fn load_zenith_store(path: &Path, current_time: &SystemTime) -> Option<HistogramMap> {
    // need to fill in time between when it was last stored and now, like the sled DB
    let mut data = std::fs::read(path).expect(DB_ERROR);
    debug!("Attempting to decompress database...");
    let mut gz = GzDecoder::new(&data[..]);
    if gz.header().is_some() {
        let mut udata = Vec::new();
        debug!("Decompressing...");
        let result = gz.read_to_end(&mut udata);
        if result.is_ok() {
            data = udata;
            debug!("Decompressed");
        }
    } else {
        // Only releases before 0.14 wrote uncompressed stores, and their layout is
        // different. bincode can misread one without returning an error (#126).
        error!("{}: store was written by zenith < 0.14", DSER_ERROR);
        return None;
    }
    let mut hm: HistogramMap = match bincode::deserialize(&data) {
        Ok(hm) => hm,
        Err(e) => {
            error!("{}: {}", DSER_ERROR, e,);
            return None;
        }
    };
    if let Some(previous_stop) = hm.previous_stop {
        if previous_stop < *current_time {
            let d = current_time
                .duration_since(previous_stop)
                .expect("Current time is before stored time. This should not happen.");
            let week_ticks = ONE_WEEK / hm.tick.as_secs();
            for v in hm.map.values_mut() {
                let data = v.data.to_mut();
                // drain anything longer than a week ago
                if data.len() as u64 > week_ticks {
                    let end = data.len() as u64 - week_ticks;
                    data.drain(0..end as usize);
                }
                // add 0s between then and now, up to the week we keep.
                let gap_ticks = (d.as_millis() / hm.tick.as_millis()).min(week_ticks as u128);
                data.resize(data.len() + gap_ticks as usize, 0);
            }
        }
    }
    Some(hm)
}

impl HistogramMap {
    pub(crate) fn new(dur: Duration, tick: Duration, db: Option<PathBuf>) -> HistogramMap {
        let current_time = SystemTime::now();
        match db {
            Some(db) => {
                debug!("Opening DB");
                let dbfile = db.join("store");

                if dbfile.exists() {
                    debug!("Zenith store exists, opening...");
                    load_zenith_store(&dbfile, &current_time)
                } else {
                    None
                }
                .unwrap_or_else(|| {
                    if let Err(e) = fs::remove_file(dbfile) {
                        error!("{}", e);
                    }
                    debug!("Starting a new database.");
                    HistogramMap {
                        map: HashMap::with_capacity(5),
                        duration: dur,
                        tick,
                        db: Some(db),
                        previous_stop: None,
                    }
                })
            }
            None => {
                debug!("Starting with no DB.");
                HistogramMap {
                    map: HashMap::with_capacity(5),
                    duration: dur,
                    tick,
                    db: None,
                    previous_stop: None,
                }
            }
        }
    }

    pub fn get_zoomed<'a>(&'a self, name: &HistogramKind, view: &View) -> Option<Histogram<'a>> {
        let h = self.get(name)?;
        let h_data = h.data();
        let h_len = h_data.len();

        if view.zoom_factor == 1 {
            let low = h_len - (view.width + view.offset);
            let high = h_len - view.offset;
            return Some(Histogram {
                data: Cow::Borrowed(&h_data[low..high]),
            });
        }

        let zf = view.zoom_factor as usize;
        let start: usize =
            h_len.saturating_sub((view.width + view.offset) * zf + view.update_number as usize);
        let end = h_len.saturating_sub(zf * view.offset);

        let new_data: Vec<_> = h_data[start..end]
            .chunks(zf)
            .map(|set| set.iter().sum::<u64>() / view.zoom_factor as u64)
            .collect();

        Some(Histogram {
            data: Cow::Owned(new_data),
        })
    }

    pub fn get(&'_ self, name: &HistogramKind) -> Option<&'_ Histogram<'_>> {
        self.map.get(name)
    }

    pub(crate) fn add_value_to(&mut self, name: &HistogramKind, val: u64) {
        let h = if let Some(h) = self.map.get_mut(name) {
            h
        } else {
            let size = (self.duration.as_secs() / self.tick.as_secs()) as usize; //smallest has to be >= 1000ms
            self.map
                .entry(name.clone())
                .or_insert_with(|| Histogram::new(size))
        };
        h.data.to_mut().push(val);
        debug!("Adding {} to {:?} chart.", val, name);
    }

    pub fn hist_duration(&self, width: usize, zoom_factor: u32) -> chrono::Duration {
        chrono::Duration::from_std(Duration::from_secs_f64(
            self.tick.as_secs_f64() * width as f64 * zoom_factor as f64,
        ))
        .expect("Unexpectedly large duration was out of range.")
    }

    pub fn histograms_width(&self) -> Option<usize> {
        self.map.iter().next().map(|(_k, h)| h.data.len())
    }

    pub(crate) fn save_histograms(&mut self) {
        if let Some(db) = &self.db {
            debug!("Saving Histograms...");
            self.previous_stop = Some(SystemTime::now());
            let dbfile = db.join("store");
            let database_open = fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(dbfile);
            match database_open {
                Ok(database) => {
                    let mut gz = GzEncoder::new(database, Compression::default());
                    gz.write_all(&bincode::serialize(self).expect(SER_ERROR))
                        .expect("Failed to compress/write to file.");
                    match gz.finish() {
                        Ok(_r) => {
                            debug!("Write Finished.");
                        }
                        Err(_e) => {
                            error!("Couldn't complete database write.");
                        }
                    };
                    let configuration = db.join(".configuration");
                    let mut configuration = fs::OpenOptions::new()
                        .create(true)
                        .write(true)
                        .truncate(true)
                        .open(configuration)
                        .expect("Couldn't open Configuration");
                    configuration
                        .write_all(format!("version={:}\n", env!("CARGO_PKG_VERSION")).as_bytes())
                        .expect("Failed to write file.");
                }
                Err(e) => {
                    exit_with_message!(
                        format!(
                            "Couldn't write to {}, error: {}",
                            db.join("store").to_string_lossy(),
                            e.to_string()
                        ),
                        1
                    );
                }
            }
        }
    }

    pub fn writes_db_store(&self) -> bool {
        self.db.is_some()
    }
}

impl Drop for HistogramMap {
    fn drop(&mut self) {
        self.save_histograms();
    }
}

#[cfg(test)]
mod tests {
    use num_traits::int;

    use super::*;
    use std::time::Duration;

    #[test]
    fn test_histogram_map_new_no_db() {
        let dur = Duration::from_secs(60 * 60);
        let tick = Duration::from_secs(2);
        let hm = HistogramMap::new(dur, tick, None);

        assert!(!hm.writes_db_store());
    }

    #[test]
    fn test_histogram_map_add_value_to() {
        let dur = Duration::from_secs(60 * 60);
        let tick = Duration::from_secs(2);
        let mut hm = HistogramMap::new(dur, tick, None);

        hm.add_value_to(&HistogramKind::Cpu, 50);
        hm.add_value_to(&HistogramKind::Cpu, 75);
        hm.add_value_to(&HistogramKind::Cpu, 100);

        let hist = hm.get(&HistogramKind::Cpu).unwrap();
        let data = hist.data();
        assert!(data.len() > 0);
        assert_eq!(data[data.len() - 3], 50);
        assert_eq!(data[data.len() - 2], 75);
        assert_eq!(data[data.len() - 1], 100);
    }

    #[test]
    fn test_histogram_map_multiple_kinds() {
        let dur = Duration::from_secs(60 * 60);
        let tick = Duration::from_secs(2);
        let mut hm = HistogramMap::new(dur, tick, None);

        hm.add_value_to(&HistogramKind::Cpu, 50);
        hm.add_value_to(&HistogramKind::Mem, 75);
        hm.add_value_to(&HistogramKind::NetTx, 1000);
        hm.add_value_to(&HistogramKind::NetRx, 2000);
        hm.add_value_to(&HistogramKind::IoRead("sda".to_string()), 500);
        hm.add_value_to(&HistogramKind::IoWrite("sda".to_string()), 300);

        // these should all be added to the last position in the histogram
        // every histogram should be same length
        let last_pos = hm.get(&HistogramKind::Cpu).unwrap().data().len() - 1;
        assert!(hm.get(&HistogramKind::Cpu).unwrap().data()[last_pos] == 50);
        assert!(hm.get(&HistogramKind::Mem).unwrap().data()[last_pos] == 75);
        assert!(hm.get(&HistogramKind::NetTx).unwrap().data()[last_pos] == 1000);
        assert!(hm.get(&HistogramKind::NetRx).unwrap().data()[last_pos] == 2000);
        assert!(
            hm.get(&HistogramKind::IoRead("sda".to_string()))
                .unwrap()
                .data()[last_pos]
                == 500
        );
        assert!(
            hm.get(&HistogramKind::IoWrite("sda".to_string()))
                .unwrap()
                .data()[last_pos]
                == 300
        );
    }

    #[test]
    fn test_histogram_map_hist_duration() {
        let dur = Duration::from_secs(60 * 60);
        let tick = Duration::from_secs(2);
        let hm = HistogramMap::new(dur, tick, None);

        let hist_dur = hm.hist_duration(100, 1);
        // 2 seconds * 100 width * 1 zoom = 200 seconds
        assert_eq!(hist_dur.num_seconds(), 200);

        let hist_dur_zoomed = hm.hist_duration(100, 2);
        // 2 seconds * 100 width * 2 zoom = 400 seconds
        assert_eq!(hist_dur_zoomed.num_seconds(), 400);
    }

    #[test]
    fn test_histogram_map_histograms_width_with_data() {
        let dur = Duration::from_secs(60 * 60);
        let tick = Duration::from_secs(2);
        let mut hm = HistogramMap::new(dur, tick, None);

        hm.add_value_to(&HistogramKind::Cpu, 50);
        hm.add_value_to(&HistogramKind::Cpu, 75);

        let width = hm.histograms_width();
        assert!(width.is_some());
        // Size should be duration / tick + number of added values
        // 3600 / 2 = 1800 initial size, plus 2 added values
        assert!(width.unwrap() == 1802);
    }

    #[test]
    fn test_histogram_map_get_zoomed_no_data() {
        let dur = Duration::from_secs(60 * 60);
        let tick = Duration::from_secs(2);
        let hm = HistogramMap::new(dur, tick, None);

        let view = View {
            zoom_factor: 1,
            update_number: 0,
            width: 10,
            offset: 0,
        };

        assert!(hm.get_zoomed(&HistogramKind::Cpu, &view).is_none());
    }

    #[test]
    fn test_histogram_map_get_zoomed_zoom_factor_1() {
        let dur = Duration::from_secs(60);
        let tick = Duration::from_secs(1);
        let mut hm = HistogramMap::new(dur, tick, None);

        // Add some values
        for i in 0..20 {
            hm.add_value_to(&HistogramKind::Cpu, i as u64);
        }

        let view = View {
            zoom_factor: 1,
            update_number: 0,
            width: 5,
            offset: 0,
        };

        let zoomed = hm.get_zoomed(&HistogramKind::Cpu, &view);
        assert!(zoomed.is_some());

        let histogram = zoomed.unwrap();
        let h_data = histogram.data();
        // Should get the last 5 values
        assert_eq!(h_data.len(), 5);
        assert_eq!(h_data[h_data.len() - 1], 19);
        assert_eq!(h_data[h_data.len() - 2], 18);
        assert_eq!(h_data[h_data.len() - 3], 17);
        assert_eq!(h_data[h_data.len() - 4], 16);
        assert_eq!(h_data[h_data.len() - 5], 15);
    }

    #[test]
    fn test_histogram_map_get_zoomed_with_offset() {
        let dur = Duration::from_secs(60);
        let tick = Duration::from_secs(1);
        let mut hm = HistogramMap::new(dur, tick, None);

        // Add some values
        for i in 0..20 {
            hm.add_value_to(&HistogramKind::Cpu, i as u64);
        }

        let view = View {
            zoom_factor: 1,
            update_number: 0,
            width: 5,
            offset: 2,
        };

        let zoomed = hm.get_zoomed(&HistogramKind::Cpu, &view);
        let histogram = zoomed.unwrap();
        let h_data = histogram.data();
        // Should get the last 5 values
        assert_eq!(h_data.len(), 5);
        assert_eq!(h_data[h_data.len() - 1], 17);
        assert_eq!(h_data[h_data.len() - 2], 16);
        assert_eq!(h_data[h_data.len() - 3], 15);
        assert_eq!(h_data[h_data.len() - 4], 14);
        assert_eq!(h_data[h_data.len() - 5], 13);
    }

    #[test]
    fn test_histogram_map_get_zoomed_with_zoom() {
        let dur = Duration::from_secs(60);
        let tick = Duration::from_secs(1);
        let mut hm = HistogramMap::new(dur, tick, None);

        // Add values: 10, 20, 30, 40 at the end
        for i in 0..10 {
            hm.add_value_to(&HistogramKind::Cpu, (i + 1) * 10);
        }

        let view = View {
            zoom_factor: 2,
            update_number: 0,
            width: 3,
            offset: 0,
        };

        let zoomed = hm.get_zoomed(&HistogramKind::Cpu, &view);
        let histogram = zoomed.unwrap();
        let h_data = histogram.data();
        assert_eq!(h_data.len(), 3);
        assert_eq!(h_data[h_data.len() - 1], 95);
        assert_eq!(h_data[h_data.len() - 2], 75);
        assert_eq!(h_data[h_data.len() - 3], 55);
    }

    #[test]
    fn test_load_store_written_before_0_14() {
        let now = SystemTime::now();
        let old: Vec<i64> = vec![0, 0, 0, 0, 7].into();
        let path = std::env::temp_dir().join(format!("zenith-legacy-{}", std::process::id()));
        fs::write(&path, bincode::serialize(&old).unwrap()).unwrap();
        let loaded = load_zenith_store(&path, &now);
        fs::remove_file(&path).unwrap();
        assert!(loaded.is_none());
    }

    /// Saves a store holding one CPU value, then loads it `gap` later.
    fn cpu_data_after_gap(name: &str, tick: Duration, gap: Duration) -> Vec<u64> {
        let stopped = SystemTime::now();
        let mut hm = HistogramMap::new(Duration::from_secs(0), tick, None);
        hm.add_value_to(&HistogramKind::Cpu, 7);
        hm.previous_stop = Some(stopped);

        let path = std::env::temp_dir().join(format!("zenith-{}-{}", name, std::process::id()));
        let mut gz = GzEncoder::new(fs::File::create(&path).unwrap(), Compression::default());
        gz.write_all(&bincode::serialize(&hm).unwrap()).unwrap();
        gz.finish().unwrap();
        let loaded = load_zenith_store(&path, &(stopped + gap));
        fs::remove_file(&path).unwrap();
        loaded
            .unwrap()
            .get(&HistogramKind::Cpu)
            .unwrap()
            .data()
            .to_vec()
    }

    #[test]
    fn test_load_store_fills_gap_with_zeros() {
        let tick = Duration::from_millis(1500);
        let data = cpu_data_after_gap("short-gap", tick, Duration::from_secs(10));
        assert_eq!(data, [7, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn test_load_store_limits_gap_to_one_week() {
        let tick = Duration::from_secs(2);
        let data = cpu_data_after_gap("long-gap", tick, Duration::from_secs(ONE_WEEK * 52));
        assert_eq!(data.len() as u64, 1 + ONE_WEEK / 2);
    }

    #[test]
    fn test_histogram_kind_gpu() {
        let gpu_use = HistogramKind::GpuUse("GPU0".to_string());
        let gpu_mem = HistogramKind::GpuMem("GPU0".to_string());

        assert_ne!(gpu_use, gpu_mem);
        assert_eq!(gpu_use, HistogramKind::GpuUse("GPU0".to_string()));
    }

    #[test]
    fn test_histogram_kind_file_system() {
        let fs1 = HistogramKind::FileSystemUsedSpace("/dev/sda1".to_string());
        let fs2 = HistogramKind::FileSystemUsedSpace("/dev/sdb1".to_string());

        assert_ne!(fs1, fs2);
        assert_eq!(
            fs1,
            HistogramKind::FileSystemUsedSpace("/dev/sda1".to_string())
        );
    }
}

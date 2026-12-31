/*!
 * Copyright 2019-2026, Benjamin Vaisvil and the zenith contributors
 */

use crate::metrics::graphics::device::{GraphicsDevice, GraphicsExt};
use crate::metrics::histogram::HistogramKind;
use crate::metrics::CPUTimeApp;
use std::fmt;
use sysinfo::{Gpu, Gpus};

impl GraphicsExt for CPUTimeApp {
    fn update_gfx_devices(&mut self) {
        self.gfx_devices.clear();

        if let Ok(gpus) = Gpus::new_with_refreshed_list() {
            for d in gpus.iter() {
                let gd = GraphicsDevice::from(d);
                self.histogram_map.add_value_to(
                    &HistogramKind::GpuUse(gd.uuid.clone()),
                    gd.gpu_utilization as u64,
                );

                self.histogram_map.add_value_to(
                    &HistogramKind::GpuMem(gd.uuid.clone()),
                    gd.mem_utilization as u64,
                );
                self.gfx_devices.push(gd);
            }
        }
    }

    fn update_total(&mut self, mut total: Option<GraphicsDevice>) {
        if self.gfx_devices.len() > 0 {
            // Update the Total "device".
            let count = self.gfx_devices.len() as u32;
            if let Some(t) = total.as_mut() {
                t.gpu_utilization /= count;
                t.mem_utilization /= count;
                t.encoder_utilization /= count;
                t.decoder_utilization /= count;
                t.power_usage /= count;
                t.max_power /= count;
                t.used_memory /= count as u64;
                t.total_memory /= count as u64;
                t.temperature /= count;
                t.temperature_max /= count;
                self.histogram_map.add_value_to(
                    &HistogramKind::GpuUse(t.uuid.clone()),
                    t.gpu_utilization as u64,
                );
                self.histogram_map.add_value_to(
                    &HistogramKind::GpuMem(t.uuid.clone()),
                    t.mem_utilization as u64,
                );
            }
            if count > 1 {
                self.gfx_devices.insert(
                    0,
                    total.expect("Multiple gfx cards present, total should have been created."),
                );
            }
        }
    }

    fn update_gpu_utilization(&mut self) {}
}

impl From<&Gpu> for GraphicsDevice {
    fn from(d: &Gpu) -> Self {
        let uuid = d.pci().to_string();
        let mut gd = GraphicsDevice::new(uuid);
        gd.total_memory = d.total_memory().unwrap_or(0);
        gd.used_memory = d.used_memory().unwrap_or(0);
        gd.name = d.model().unwrap_or("unknown").to_string();
        // not supported by sysinfo
        gd.clock = 0;
        gd.max_clock = 0;
        gd.power_usage = 0;
        gd.max_power = 0;
        gd.temperature = 0;
        gd.temperature_max = 0;
        gd.decoder_utilization = 0;
        gd.encoder_utilization = 0;
        gd.mem_utilization = 0;

        gd.gpu_utilization = d.usage().unwrap_or(0.0) as u32;

        gd
    }
}

impl fmt::Display for GraphicsDevice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: GPU: {}% MEM: {}%",
            self.name, self.gpu_utilization, self.mem_utilization
        )
    }
}

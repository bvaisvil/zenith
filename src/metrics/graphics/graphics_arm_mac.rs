/*!
 * Copyright 2019-2026, Benjamin Vaisvil and the zenith contributors
 */

use crate::metrics::graphics::device::{GraphicsDevice, GraphicsExt};
use crate::metrics::histogram::HistogramKind;
use crate::metrics::CPUTimeApp;
use crate::util::percent_of;
use core_foundation::base::{kCFAllocatorDefault, CFType, TCFType};
use core_foundation::dictionary::{CFDictionary, CFMutableDictionaryRef};
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};
use objc2_metal::{MTLCreateSystemDefaultDevice, MTLDevice};
use std::fmt;
use std::os::raw::c_char;

fn gpu_memory_limit() -> Option<u64> {
    let device = MTLCreateSystemDefaultDevice()?;
    Some(device.recommendedMaxWorkingSetSize())
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {}

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOServiceMatching(name: *const c_char) -> CFMutableDictionaryRef;
    fn IOServiceGetMatchingService(port: u32, matching: CFMutableDictionaryRef) -> u32;
    fn IORegistryEntryCreateCFProperty(
        entry: u32,
        key: CFStringRef,
        allocator: core_foundation::base::CFAllocatorRef,
        options: u32,
    ) -> *const std::ffi::c_void;
    fn IOObjectRelease(object: u32) -> i32;
}

fn get_gpu_property(key: &'static str) -> Option<CFType> {
    let key = CFString::from_static_string(key);
    unsafe {
        let service =
            IOServiceGetMatchingService(0, IOServiceMatching(b"IOAccelerator\0".as_ptr().cast()));
        if service == 0 {
            return None;
        }

        let property = IORegistryEntryCreateCFProperty(
            service,
            key.as_concrete_TypeRef(),
            kCFAllocatorDefault,
            0,
        );
        IOObjectRelease(service);
        if property.is_null() {
            return None;
        }
        Some(CFType::wrap_under_create_rule(property))
    }
}

fn get_gpu_performance_stats() -> Option<CFDictionary<CFString, CFType>> {
    let dict = get_gpu_property("PerformanceStatistics")?.downcast::<CFDictionary>()?;
    Some(unsafe { CFDictionary::wrap_under_get_rule(dict.as_concrete_TypeRef()) })
}

fn get_gpu_name() -> Option<String> {
    Some(
        get_gpu_property("model")?
            .downcast::<CFString>()?
            .to_string(),
    )
}

impl GraphicsExt for CPUTimeApp {
    fn update_gfx_devices(&mut self) {
        self.gfx_devices.clear();
        let Some(stats) = get_gpu_performance_stats() else {
            return;
        };
        let get = |name: &'static str| {
            stats
                .find(CFString::from_static_string(name))
                .and_then(|v| v.downcast::<CFNumber>())
                .and_then(|n| n.to_i64())
        };
        let mut gd = GraphicsDevice::new("apple_gpu".to_string());
        gd.name = get_gpu_name().unwrap_or("Unknown".to_string());
        gd.total_memory = gpu_memory_limit().unwrap_or(0);
        gd.used_memory = get("Alloc system memory").map(|v| v as u64).unwrap_or(0);
        gd.mem_utilization = percent_of(gd.used_memory, gd.total_memory) as u32;
        gd.gpu_utilization = get("Device Utilization %").map(|v| v as u32).unwrap_or(0);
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

    fn update_total(&mut self, mut total: Option<GraphicsDevice>) {
        if !self.gfx_devices.is_empty() {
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

impl fmt::Display for GraphicsDevice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: GPU: {}% MEM: {}%",
            self.name, self.gpu_utilization, self.mem_utilization
        )
    }
}

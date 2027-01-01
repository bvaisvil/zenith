/*!
 * Copyright 2019-2027, Benjamin Vaisvil and the zenith contributors
 */

use crate::metrics::graphics::device::{GraphicsDevice, GraphicsExt};
use crate::metrics::histogram::HistogramKind;
use crate::metrics::CPUTimeApp;
use crate::util::percent_of;
use core_foundation::array::CFArray;
use core_foundation::base::{kCFAllocatorDefault, CFType, TCFType};
use core_foundation::dictionary::{CFDictionary, CFMutableDictionaryRef};
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};
use objc2_metal::{MTLCreateSystemDefaultDevice, MTLDevice};
use std::collections::HashMap;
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
    fn IOServiceGetMatchingServices(
        port: u32,
        matching: CFMutableDictionaryRef,
        iter: *mut u32,
    ) -> i32;
    fn IORegistryEntryGetChildIterator(entry: u32, plane: *const c_char, iter: *mut u32) -> i32;
    fn IORegistryEntryCreateCFProperty(
        entry: u32,
        key: CFStringRef,
        allocator: core_foundation::base::CFAllocatorRef,
        options: u32,
    ) -> *const std::ffi::c_void;
    fn IOIteratorNext(iter: u32) -> u32;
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

fn get_gpu_process_time() -> HashMap<u32, u64> {
    let mut process_map = HashMap::new();
    let mut gpu_iter = 0;
    unsafe {
        let gpus = IOServiceGetMatchingServices(
            0,
            IOServiceMatching(b"IOAccelerator\0".as_ptr().cast()),
            &mut gpu_iter,
        );
        if gpus == 0 {
            loop {
                let gpu = IOIteratorNext(gpu_iter);
                if gpu == 0 {
                    break;
                }
                let mut child_iter = 0;
                let children = IORegistryEntryGetChildIterator(
                    gpu,
                    b"IOService\0".as_ptr().cast(),
                    &mut child_iter,
                );
                IOObjectRelease(gpu);
                if children == 0 {
                    loop {
                        let child = IOIteratorNext(child_iter);
                        if child == 0 {
                            break;
                        }
                        if let Some(details) = get_process_details(child) {
                            *process_map.entry(details.0).or_insert(0) += details.1;
                        }
                        IOObjectRelease(child);
                    }
                }
                IOObjectRelease(child_iter);
            }
        }
        IOObjectRelease(gpu_iter);
    }
    process_map
}

fn get_process_details(process: u32) -> Option<(u32, u64)> {
    let pid: u32 = get_property(process, "IOUserClientCreator")?
        .downcast::<CFString>()?
        .to_string()
        .strip_prefix("pid ")?
        .split(",")
        .next()?
        .trim()
        .parse()
        .ok()?;
    // example
    //   |     "AppUsage" = ({"API"="Metal","lastSubmittedTime"=691194931805708,"accumulatedGPUTime"=44590351755416},
    // {"API"="Metal","lastSubmittedTime"=686755755927166,"accumulatedGPUTime"=274960833},
    // {"API"="Metal","lastSubmittedTime"=628263139290541,"accumulatedGPUTime"=327222583})
    //   |     "IOUserClientCreator" = "pid 394, WindowServer"
    let mut usage: u64 = 0;
    let usages = get_property(process, "AppUsage")?.downcast::<CFArray>()?;
    let key = CFString::from_static_string("accumulatedGPUTime");
    for u in usages.into_iter() {
        let dict: CFDictionary<CFString, CFType> =
            unsafe { CFDictionary::wrap_under_get_rule((*u).cast()) };
        // in ns
        usage += dict.find(&key)?.downcast::<CFNumber>()?.to_i64()? as u64;
    }
    Some((pid, usage))
}

fn get_property(entry: u32, key: &'static str) -> Option<CFType> {
    let key_s = CFString::from_static_string(key);
    let p = unsafe {
        IORegistryEntryCreateCFProperty(entry, key_s.as_concrete_TypeRef(), kCFAllocatorDefault, 0)
    };
    if !p.is_null() {
        unsafe { Some(CFType::wrap_under_create_rule(p)) }
    } else {
        None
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

    fn update_gpu_utilization(&mut self) {
        for proc in self.process_map.values_mut() {
            proc.gpu_usage = 0;
        }
        let tick_ns = self.histogram_map.tick.as_nanos() as f64;
        for p in get_gpu_process_time().iter() {
            let proc = self.process_map.get_mut(p.0);
            if let Some(proc) = proc {
                let elapsed_gpu_time = p.1.saturating_sub(proc.previous_gpu_time);
                if (elapsed_gpu_time as f64) < tick_ns {
                    proc.gpu_usage = (p.1.saturating_sub(proc.previous_gpu_time) as f64 / tick_ns
                        * 100.0) as u64;
                }

                proc.previous_gpu_time = *p.1;
            }
        }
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

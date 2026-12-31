pub mod device;
#[cfg(all(target_os = "macos", gpu))]
pub mod graphics_arm_mac;
#[cfg(not(gpu))]
pub mod graphics_none;
#[cfg(all(target_os = "linux", feature = "nvidia"))]
pub mod graphics_nvidia;

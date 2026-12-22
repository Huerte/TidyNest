//! What only one kind of device can do. The rest of the app asks here and does not care which
//! it runs on.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(not(windows))]
mod android;
#[cfg(not(windows))]
pub use self::android::*;

#[derive(serde::Serialize)]
pub struct Space {
    pub free: u64,
    pub total: u64,
}

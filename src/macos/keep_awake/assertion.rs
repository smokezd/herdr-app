use std::ffi::{CStr, c_char, c_void};
use std::ptr;
use std::time::Duration;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(allocator: *const c_void, text: *const c_char, encoding: u32) -> *const c_void;
    fn CFRelease(value: *const c_void);
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMAssertionCreateWithDescription(
        kind: *const c_void,
        name: *const c_void,
        details: *const c_void,
        reason: *const c_void,
        bundle: *const c_void,
        timeout: f64,
        timeout_action: *const c_void,
        id: *mut u32,
    ) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
}

struct CfString(*const c_void);

impl CfString {
    fn new(text: &CStr) -> Option<Self> {
        const UTF8: u32 = 0x0800_0100;
        // Null selects the default allocator. The CStr stays valid for the call.
        let value = unsafe { CFStringCreateWithCString(ptr::null(), text.as_ptr(), UTF8) };
        (!value.is_null()).then(|| Self(value))
    }
}

impl Drop for CfString {
    fn drop(&mut self) {
        // This value came from a successful Core Foundation create call.
        unsafe { CFRelease(self.0) };
    }
}

/// A process-owned idle-sleep assertion that macOS also releases on process exit.
pub(super) struct Assertion(u32);

impl Assertion {
    pub(super) fn acquire(remaining: Duration) -> Result<Self, &'static str> {
        let kind = CfString::new(c"PreventUserIdleSystemSleep").ok_or("could not allocate assertion type")?;
        let name = CfString::new(c"Herdr local agents are working").ok_or("could not allocate assertion name")?;
        let action = CfString::new(c"TimeoutActionTurnOff").ok_or("could not allocate assertion timeout action")?;
        let mut id = 0;
        // The strings live through the call. Null omits the optional descriptions.
        let result = unsafe {
            IOPMAssertionCreateWithDescription(
                kind.0,
                name.0,
                ptr::null(),
                ptr::null(),
                ptr::null(),
                remaining.as_secs_f64(),
                action.0,
                &mut id,
            )
        };
        if result != 0 {
            tracing::warn!("IOPMAssertionCreateWithDescription returned {result:#x}");
            return Err("macOS declined the idle-sleep assertion");
        }
        Ok(Self(id))
    }
}

impl Drop for Assertion {
    fn drop(&mut self) {
        // Each successful acquisition owns exactly one release.
        let result = unsafe { IOPMAssertionRelease(self.0) };
        if result != 0 {
            tracing::warn!("IOPMAssertionRelease returned {result:#x}");
        }
    }
}

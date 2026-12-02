/// Seconds the local clock is ahead of UTC right now (0 where the system
/// can't be asked).
#[cfg(unix)]
pub fn local_utc_offset() -> i64 {
    // SAFETY: plain libc calls on local values; an all-zero `tm` is valid.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return 0;
        }
        tm.tm_gmtoff as i64
    }
}

#[cfg(not(unix))]
pub fn local_utc_offset() -> i64 {
    0
}

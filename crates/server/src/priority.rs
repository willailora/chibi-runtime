//! Speak in time while other programs use every core. At normal priority one sentence, half a second on an idle core,
//! took up to 22 seconds with the CPU at 97% (2026-12-24, i9-14900K, 4 threads); above normal it stayed within 2. The
//! work is a few hundred milliseconds at a time, so going a little ahead costs the others next to nothing.

/// Puts this process at above-normal priority. It stays at normal when Windows refuses, and on other systems.
#[cfg(windows)]
pub fn raise() {
    const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x8000;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn SetPriorityClass(process: isize, class: u32) -> i32;
    }
    unsafe { SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS) };
}

#[cfg(not(windows))]
pub fn raise() {}

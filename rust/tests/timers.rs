use coverglow::win::desktop::exact_timers;
use windows::Win32::System::Threading::*;

/// Without this Windows drops the 1 ms timer when it likes, and most pictures of a fade come 15 ms late.
#[test]
fn windows_is_told_to_keep_the_exact_timer() {
    let rules = || {
        let mut s = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ..Default::default() };
        // SAFETY: s lives through the call and its size is given.
        unsafe { GetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, (&raw mut s).cast(), size_of_val(&s) as u32) }.unwrap();
        (s.ControlMask & PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, s.StateMask)
    };
    assert_eq!(rules().0, 0); // Windows decides
    exact_timers();
    assert_eq!(rules(), (PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, 0));
}

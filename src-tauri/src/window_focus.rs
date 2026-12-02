#[cfg(windows)]
pub fn focus_pid(target: u32) -> bool {
    use std::ffi::c_void;

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(callback: Option<extern "system" fn(*mut c_void, isize) -> i32>, param: isize) -> i32;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut u32) -> u32;
        fn IsWindowVisible(hwnd: *mut c_void) -> i32;
        fn ShowWindow(hwnd: *mut c_void, command: i32) -> i32;
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
    }

    extern "system" fn find_window(hwnd: *mut c_void, param: isize) -> i32 {
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid as isize == param {
                ShowWindow(hwnd, 9); // SW_RESTORE
                SetForegroundWindow(hwnd);
                return 0;
            }
        }
        1
    }

    unsafe { EnumWindows(Some(find_window), target as isize) == 0 }
}

#[cfg(not(windows))]
pub fn focus_pid(_target: u32) -> bool {
    false
}

#[cfg(windows)]
pub fn focus_pid(target: u32) -> bool {
    use std::ffi::c_void;
    use std::ptr;

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(callback: Option<extern "system" fn(*mut c_void, isize) -> i32>, param: isize) -> i32;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut u32) -> u32;
        fn IsWindowVisible(hwnd: *mut c_void) -> i32;
        fn ShowWindow(hwnd: *mut c_void, command: i32) -> i32;
        fn BringWindowToTop(hwnd: *mut c_void) -> i32;
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
        fn GetForegroundWindow() -> *mut c_void;
        fn GetCurrentThreadId() -> u32;
        fn AttachThreadInput(id_attach: u32, id_attach_to: u32, attach: i32) -> i32;
    }

    struct FindContext {
        target: u32,
        found: *mut c_void,
    }

    extern "system" fn find_window(hwnd: *mut c_void, param: isize) -> i32 {
        unsafe {
            let ctx = &mut *(param as *mut FindContext);
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == ctx.target {
                ctx.found = hwnd;
                return 0;
            }
        }
        1
    }

    unsafe {
        let mut context = FindContext {
            target,
            found: ptr::null_mut(),
        };
        EnumWindows(Some(find_window), &mut context as *mut _ as isize);
        if context.found.is_null() {
            return false;
        }

        let hwnd = context.found;
        let foreground = GetForegroundWindow();
        let foreground_thread = GetWindowThreadProcessId(foreground, ptr::null_mut());
        let target_thread = GetWindowThreadProcessId(hwnd, ptr::null_mut());
        let current_thread = GetCurrentThreadId();

        // Windows 前台锁：附加到前台线程与目标线程，才能可靠地切换前台窗口
        let attached_foreground = foreground_thread != current_thread
            && AttachThreadInput(current_thread, foreground_thread, 1) != 0;
        let attached_target = target_thread != current_thread
            && target_thread != foreground_thread
            && AttachThreadInput(current_thread, target_thread, 1) != 0;

        ShowWindow(hwnd, 9); // SW_RESTORE
        BringWindowToTop(hwnd);
        let ok = SetForegroundWindow(hwnd) != 0;

        if attached_target {
            AttachThreadInput(current_thread, target_thread, 0);
        }
        if attached_foreground {
            AttachThreadInput(current_thread, foreground_thread, 0);
        }
        ok
    }
}

#[cfg(not(windows))]
pub fn focus_pid(_target: u32) -> bool {
    false
}

/// 把 scrcpy 快捷键发送给对应投屏窗口（MOD 默认是左 Alt）
#[cfg(windows)]
pub fn send_scrcpy_shortcut(target: u32, shortcut: &str) -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn keybd_event(vk: u8, scan: u8, flags: u32, extra: usize);
    }

    const VK_MENU: u8 = 0x12;
    const VK_SHIFT: u8 = 0x10;
    const KEYEVENTF_KEYUP: u32 = 0x0002;

    // (需要 Shift, 虚拟键码)；F11 不需要 MOD
    let (shift, key, use_mod): (bool, u8, bool) = match shortcut {
        "fullscreen" => (false, 0x7A, false), // VK_F11
        "pause" => (false, b'Z', true),
        "resume" => (true, b'Z', true),
        "reset_video" => (true, b'R', true),
        "pixel_perfect" => (false, b'G', true),
        "remove_blackbars" => (false, b'W', true),
        "rotate_left" => (false, 0x25, true),
        "rotate_right" => (false, 0x27, true),
        "flip_h" => (true, 0x25, true),
        "flip_v" => (true, 0x26, true),
        "fps" => (false, b'I', true),
        _ => return false,
    };

    if !focus_pid(target) {
        return false;
    }

    unsafe {
        if shift {
            keybd_event(VK_SHIFT, 0, 0, 0);
        }
        if use_mod {
            keybd_event(VK_MENU, 0, 0, 0);
        }
        keybd_event(key, 0, 0, 0);
        keybd_event(key, 0, KEYEVENTF_KEYUP, 0);
        if use_mod {
            keybd_event(VK_MENU, 0, KEYEVENTF_KEYUP, 0);
        }
        if shift {
            keybd_event(VK_SHIFT, 0, KEYEVENTF_KEYUP, 0);
        }
    }
    true
}

#[cfg(not(windows))]
pub fn send_scrcpy_shortcut(_target: u32, _shortcut: &str) -> bool {
    false
}

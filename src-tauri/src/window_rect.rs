//! 查找 scrcpy 投屏画面窗口的位置和尺寸（Windows Win32 API）。
//! scrcpy 使用 SDL，其窗口类名为 "SDL_app"，据此识别（标题不稳定，可能是设备名）。
//! 不引入 windows crate，直接声明所需 Win32 函数。

#[cfg(target_os = "windows")]
mod win {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::ffi::c_void;

    type HWND = *mut c_void;
    type BOOL = i32;

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    pub struct RECT {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }

    type EnumWindowsProc = Option<extern "system" fn(HWND, isize) -> BOOL>;

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(lpEnumFunc: EnumWindowsProc, lParam: isize) -> BOOL;
        fn IsWindowVisible(hWnd: HWND) -> BOOL;
        fn GetClassNameW(hWnd: HWND, lpClassName: *mut u16, nMaxCount: i32) -> i32;
        fn GetWindowRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;
    }

    fn window_class(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if n <= 0 { return String::new(); }
        OsString::from_wide(&buf[..n as usize]).to_string_lossy().into_owned()
    }

    extern "system" fn enum_cb(hwnd: HWND, lparam: isize) -> BOOL {
        unsafe {
            if IsWindowVisible(hwnd) == 0 { return 1; }
            // scrcpy 的 SDL 窗口类名为 "SDL_app"
            if window_class(hwnd) == "SDL_app" {
                let out = &mut *(lparam as *mut Option<(i32, i32, i32, i32)>);
                let mut r = RECT::default();
                if GetWindowRect(hwnd, &mut r) != 0 {
                    *out = Some((r.left, r.top, r.right - r.left, r.bottom - r.top));
                    return 0; // 找到，停止枚举
                }
            }
        }
        1
    }

    /// 返回 scrcpy 投屏窗口的 (x, y, width, height)（物理像素），找不到返回 None
    pub fn find_scrcpy_window() -> Option<(i32, i32, i32, i32)> {
        let mut out: Option<(i32, i32, i32, i32)> = None;
        unsafe {
            EnumWindows(Some(enum_cb), &mut out as *mut _ as isize);
        }
        out
    }
}

/// 跨平台入口：非 Windows 返回 None
pub fn scrcpy_window_bounds() -> Option<(i32, i32, i32, i32)> {
    #[cfg(target_os = "windows")]
    { win::find_scrcpy_window() }
    #[cfg(not(target_os = "windows"))]
    { None }
}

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
        fn IsIconic(hWnd: HWND) -> BOOL;
        fn GetClassNameW(hWnd: HWND, lpClassName: *mut u16, nMaxCount: i32) -> i32;
        fn GetWindowRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;
        fn SetWindowLongPtrW(hWnd: HWND, nIndex: i32, dwNewLong: isize) -> isize;
    }
    const GWLP_HWNDPARENT: i32 = -8;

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

    extern "system" fn enum_hwnd_cb(hwnd: HWND, lparam: isize) -> BOOL {
        unsafe {
            if IsWindowVisible(hwnd) == 0 { return 1; }
            if window_class(hwnd) == "SDL_app" {
                let out = &mut *(lparam as *mut Option<HWND>);
                *out = Some(hwnd);
                return 0;
            }
        }
        1
    }

    /// 找到 scrcpy 投屏窗口的原生句柄
    pub fn find_scrcpy_hwnd() -> Option<HWND> {
        let mut out: Option<HWND> = None;
        unsafe {
            EnumWindows(Some(enum_hwnd_cb), &mut out as *mut _ as isize);
        }
        out
    }

    /// 窗口是否最小化
    pub fn is_minimized(hwnd: HWND) -> bool {
        unsafe { IsIconic(hwnd) != 0 }
    }

    /// 把 controller 窗口设为 scrcpy 窗口的 owned window：
    /// 只在 owner 之上显示，owner 最小化时自动隐藏，被其它窗口遮挡时跟随 owner 被遮挡。
    /// owner 传 None 则取消 owner（置空）。
    fn set_owner(child: HWND, owner: Option<HWND>) {
        let value = owner.map(|h| h as isize).unwrap_or(0);
        unsafe {
            SetWindowLongPtrW(child, GWLP_HWNDPARENT, value);
        }
    }

    /// 外部统一入口：用原生句柄数值设置 owner（child 为 Tauri 提供的 isize 句柄）。
    pub fn set_owner_raw(child: isize, owner: Option<isize>) {
        if child == 0 { return; }
        set_owner(child as HWND, owner.map(|h| h as HWND));
    }
}

/// 把悬浮控制窗口绑定到 scrcpy 投屏窗口为 owned window（仅 Windows）。
/// child_hwnd 由调用方通过 Tauri 的 WebviewWindow::hwnd() 提供（原生句柄，
/// 不依赖窗口标题——HTML 的 <title> 会覆盖 conf 里的标题）。
/// 返回是否成功绑定。
pub fn bind_controller_owner(child_hwnd: isize) -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::sync::atomic::{AtomicIsize, Ordering};
        static BOUND_OWNER: AtomicIsize = AtomicIsize::new(0);
        if child_hwnd != 0 {
            if let Some(owner) = win::find_scrcpy_hwnd() {
                let owner_raw = owner as isize;
                // 已绑定到同一 owner 则跳过，避免每 200ms 重复设置打断 z-order
                if BOUND_OWNER.load(Ordering::Relaxed) == owner_raw {
                    return true;
                }
                win::set_owner_raw(child_hwnd, Some(owner_raw));
                BOUND_OWNER.store(owner_raw, Ordering::Relaxed);
                return true;
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    { let _ = (child_hwnd); }
    false
}

/// 投屏窗口是否处于最小化状态（仅 Windows；找不到窗口返回 false）。
pub fn scrcpy_minimized() -> bool {
    #[cfg(target_os = "windows")]
    {
        if let Some(hwnd) = win::find_scrcpy_hwnd() {
            return win::is_minimized(hwnd);
        }
    }
    #[cfg(not(target_os = "windows"))]
    { let _ = (); }
    false
}

/// 取消 controller 的 owner（传入 Tauri 提供的原生句柄）。
pub fn unbind_controller_owner(child_hwnd: isize) {
    #[cfg(target_os = "windows")]
    {
        if child_hwnd != 0 {
            win::set_owner_raw(child_hwnd, None);
        }
    }
    #[cfg(not(target_os = "windows"))]
    { let _ = (child_hwnd); }
}

/// 跨平台入口：非 Windows 返回 None
pub fn scrcpy_window_bounds() -> Option<(i32, i32, i32, i32)> {
    #[cfg(target_os = "windows")]
    { win::find_scrcpy_window() }
    #[cfg(not(target_os = "windows"))]
    { None }
}

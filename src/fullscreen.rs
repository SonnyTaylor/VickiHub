//! Borderless fullscreen for a game's window, letterboxed.
//!
//! The projects open a normal window with a title bar; once it shows, its frame
//! goes and it covers its monitor — but at the title's own aspect, centred, with
//! black bars filling the rest. An Xbox title renders 16:9; on a 21:9 monitor a
//! window stretched to the whole screen is a stretched picture, and there is no
//! option in the emulator to fix that, so the launcher sizes the window instead
//! and paints what is left over.
//!
//! `VICKIHUB_ASPECT` overrides the target ("21:9", "16:10", "4:3"); it defaults
//! to 16:9. `VICKIHUB_LETTERBOX=0` fits the window to the monitor as before,
//! for anyone who would rather have the stretch.
//!
//! Done again for a minute in case the game remakes its window.

#[cfg(windows)]
pub fn keep_borderless(pid: u32) {
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let mut done_once = false;
        let mut bars: Option<HWND> = None;
        let aspect = target_aspect();
        // What was last applied, so the window is only touched when something
        // actually changed: re-issuing SetWindowPos every 700ms fights the game.
        let mut applied: Option<(bool, i32, i32, i32, i32, bool)> = None;

        // For as long as the game's window exists — a session, not a minute.
        // Stopping early would leave the game topmost and every dialog of the
        // launcher hidden behind it, which is exactly what happened when this
        // loop gave up after 60 seconds.
        while started.elapsed() < std::time::Duration::from_secs(12 * 60 * 60) {
            pump_messages();
            match find_window(pid) {
                Some(hwnd) => {
                    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
                    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
                    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                    let have_monitor = unsafe { GetMonitorInfoW(monitor, &mut info) } != 0;
                    let full = if have_monitor { info.rcMonitor } else { RECT { left: 0, top: 0, right: 0, bottom: 0 } };
                    let target = if have_monitor { fit(full, aspect) } else { full };

                    if !same_rect(hwnd, target) || !is_borderless(hwnd) {
                        make_borderless(hwnd, target);
                        if !done_once {
                            unsafe { SetForegroundWindow(hwnd) };
                        }
                        done_once = true;
                    }

                    // Topmost only while the game owns the foreground: a window
                    // narrower than the monitor can never make the shell hide the
                    // taskbar, so being above it is the only way the picture is not
                    // sitting under the clock. Dropped the moment anything else is
                    // focused, so Alt-Tab works and the launcher's own dialogs can
                    // be seen over the game.
                    let focused = foreground_pid() == Some(pid);
                    let needs_bars = have_monitor
                        && (target.left > full.left
                            || target.right < full.right
                            || target.top > full.top
                            || target.bottom < full.bottom);

                    let state_now = (focused, target.left, target.top, target.right, target.bottom, needs_bars);
                    if applied != Some(state_now) {
                        applied = Some(state_now);
                        let after = if focused { HWND_TOPMOST } else { HWND_NOTOPMOST };
                        unsafe {
                            SetWindowPos(hwnd, after, target.left, target.top, target.right - target.left, target.bottom - target.top, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                        }
                        if needs_bars {
                            let h = *bars.get_or_insert_with(|| unsafe { create_backdrop(full) });
                            if !h.is_null() {
                                unsafe {
                                    if focused {
                                        // Right underneath the game: above the
                                        // taskbar, below the picture.
                                        SetWindowPos(h, hwnd, full.left, full.top, full.right - full.left, full.bottom - full.top, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                                    } else {
                                        ShowWindow(h, SW_HIDE);
                                    }
                                }
                            }
                        }
                    } else if let Some(h) = bars {
                        // Bars no longer needed on this monitor.
                        if !needs_bars {
                            unsafe { DestroyWindow(h) };
                            bars = None;
                        }
                    }
                }
                None => {
                    if done_once {
                        // The window went: the game ended.
                        if let Some(h) = bars.take() {
                            unsafe { DestroyWindow(h) };
                        }
                        return;
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(if done_once { 700 } else { 300 }));
        }
        if let Some(h) = bars.take() {
            unsafe { DestroyWindow(h) };
        }
    });
}

#[cfg(not(windows))]
pub fn keep_borderless(_pid: u32) {}

#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

/// 16:9 unless `VICKIHUB_ASPECT` says otherwise ("21:9", "16:10", "4:3").
#[cfg(windows)]
fn target_aspect() -> f64 {
    if std::env::var("VICKIHUB_LETTERBOX").map(|v| v == "0" || v.eq_ignore_ascii_case("false")).unwrap_or(false) {
        return 0.0; // 0 means "fill the monitor", the old behaviour
    }
    let raw = std::env::var("VICKIHUB_ASPECT").unwrap_or_default();
    let parsed = raw
        .split_once(':')
        .and_then(|(w, h)| Some((w.trim().parse::<f64>().ok()?, h.trim().parse::<f64>().ok()?)))
        .or_else(|| raw.split_once('/').and_then(|(w, h)| Some((w.trim().parse::<f64>().ok()?, h.trim().parse::<f64>().ok()?))))
        .filter(|(w, h)| *w > 0.1 && *h > 0.1)
        .map(|(w, h)| w / h);
    parsed.unwrap_or(16.0 / 9.0)
}

/// The biggest rect of `aspect` that fits in `mon`, centred. A zero aspect (or
/// one that matches the monitor) gives the monitor itself.
#[cfg(windows)]
fn fit(mon: RECT, aspect: f64) -> RECT {
    if aspect < 0.1 {
        return mon;
    }
    let mw = (mon.right - mon.left) as f64;
    let mh = (mon.bottom - mon.top) as f64;
    if mw <= 0.0 || mh <= 0.0 {
        return mon;
    }
    let (w, h) = if mw / mh > aspect { (mh * aspect, mh) } else { (mw, mw / aspect) };
    // Whole pixels, and even ones: some scalers dislike odd sizes.
    let w = ((w / 2.0).floor() * 2.0).max(2.0);
    let h = ((h / 2.0).floor() * 2.0).max(2.0);
    let x = mon.left + (((mw - w) / 2.0).round() as i32);
    let y = mon.top + (((mh - h) / 2.0).round() as i32);
    RECT { left: x, top: y, right: x + w as i32, bottom: y + h as i32 }
}

#[cfg(windows)]
fn same_rect(hwnd: HWND, want: RECT) -> bool {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: a live window handle and an out pointer.
    if unsafe { GetWindowRect(hwnd, &mut r) } == 0 {
        return false;
    }
    (r.left - want.left).abs() <= 2 && (r.top - want.top).abs() <= 2 && (r.right - want.right).abs() <= 2 && (r.bottom - want.bottom).abs() <= 2
}

/// The process that owns the focused window, if any.
#[cfg(windows)]
fn foreground_pid() -> Option<u32> {
    // SAFETY: no arguments; the handle is only compared.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return None;
    }
    let mut pid = 0u32;
    // SAFETY: a live foreground window and an out pointer.
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    (pid != 0).then_some(pid)
}

/// The biggest visible top-level window of process `pid`.
#[cfg(windows)]
fn find_window(pid: u32) -> Option<HWND> {
    struct Search {
        pid: u32,
        best: HWND,
        area: i64,
    }
    unsafe extern "system" fn each(hwnd: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the `Search` below, alive during the enumeration.
        let s = unsafe { &mut *(data as *mut Search) };
        let mut owner = 0u32;
        // SAFETY: a window handle from the enumeration.
        unsafe { GetWindowThreadProcessId(hwnd, &mut owner) };
        if owner == s.pid && unsafe { IsWindowVisible(hwnd) } != 0 {
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            // SAFETY: as above, and an out pointer.
            unsafe { GetWindowRect(hwnd, &mut r) };
            let area = i64::from(r.right - r.left) * i64::from(r.bottom - r.top);
            if area > s.area {
                s.area = area;
                s.best = hwnd;
            }
        }
        1
    }
    let mut s = Search { pid, best: std::ptr::null_mut(), area: 0 };
    // SAFETY: the callback reads `s` only during this call.
    unsafe { EnumWindows(Some(each), &mut s as *mut Search as LPARAM) };
    (!s.best.is_null() && s.area > 200 * 200).then_some(s.best)
}

#[cfg(windows)]
fn is_borderless(hwnd: HWND) -> bool {
    // SAFETY: a live window handle.
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
    style & WS_CAPTION == 0
}

#[cfg(windows)]
fn make_borderless(hwnd: HWND, target: RECT) {
    // SAFETY: a live window of the game's; only its frame and place change.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let frame = WS_CAPTION | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU;
        SetWindowLongPtrW(hwnd, GWL_STYLE, ((style & !frame) | WS_POPUP | WS_VISIBLE) as isize);
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let edges = WS_EX_DLGMODALFRAME | WS_EX_CLIENTEDGE | WS_EX_STATICEDGE | WS_EX_WINDOWEDGE;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (ex & !edges) as isize);
        SetWindowPos(
            hwnd,
            HWND_TOP,
            target.left,
            target.top,
            target.right - target.left,
            target.bottom - target.top,
            SWP_FRAMECHANGED | SWP_SHOWWINDOW | SWP_NOACTIVATE,
        );
        SetForegroundWindow(hwnd);
    }
}

/// A black, click-through-ish window behind the game covering the whole
/// monitor: this is what makes the bars black instead of desktop.
#[cfg(windows)]
unsafe fn create_backdrop(rect: RECT) -> HWND {
    let class_name: Vec<u16> = "VickiHubLetterbox\0".encode_utf16().collect();
    let title: Vec<u16> = "VickiHub letterbox\0".encode_utf16().collect();
    let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
    let brush = unsafe { GetStockObject(BLACK_BRUSH) };

    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(DefWindowProcW),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: std::ptr::null_mut(),
        hCursor: std::ptr::null_mut(),
        hbrBackground: brush as HBRUSH,
        lpszMenuName: std::ptr::null(),
        lpszClassName: class_name.as_ptr(),
    };
    unsafe { RegisterClassW(&wc) };

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_VISIBLE,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        // Without the layered style it still paints; try the plain one.
        return unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP | WS_VISIBLE,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinst,
                std::ptr::null(),
            )
        };
    }
    unsafe {
        // Opaque black; clicks fall through it to whatever is underneath, so it
        // never eats a click meant for the game or for the desktop.
        SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    hwnd
}

/// The backdrop only paints if its messages are dispatched, and this thread is
/// not a UI thread: pump, then get on with the waiting.
#[cfg(windows)]
fn pump_messages() {
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    // SAFETY: standard PeekMessage loop; the thread owns no other windows.
    while unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(all(windows, test))]
mod tests {
    use super::fit;
    use windows_sys::Win32::Foundation::RECT;

    fn rect(l: i32, t: i32, w: i32, h: i32) -> RECT {
        RECT { left: l, top: t, right: l + w, bottom: t + h }
    }

    #[test]
    fn ultrawide_gets_pillarboxed() {
        // 2560x1080 with a 16:9 title: full height, 1920 wide, centred.
        let r = fit(rect(0, 0, 2560, 1080), 16.0 / 9.0);
        assert_eq!(r.bottom - r.top, 1080);
        assert_eq!(r.right - r.left, 1920);
        assert_eq!(r.left, 320);
        assert_eq!(r.right, 2240);
    }

    #[test]
    fn a_16_9_monitor_is_untouched() {
        let r = fit(rect(0, 0, 1920, 1080), 16.0 / 9.0);
        assert_eq!((r.left, r.top, r.right, r.bottom), (0, 0, 1920, 1080));
    }

    #[test]
    fn a_tall_monitor_gets_letterboxed() {
        // 16:10 panel, 16:9 title: full width, shorter, centred vertically.
        let r = fit(rect(0, 0, 1920, 1200), 16.0 / 9.0);
        assert_eq!(r.right - r.left, 1920);
        assert_eq!(r.bottom - r.top, 1080);
        assert_eq!(r.top, 60);
    }

    #[test]
    fn zero_aspect_means_fill_the_monitor() {
        let r = fit(rect(0, 0, 2560, 1080), 0.0);
        assert_eq!((r.left, r.top, r.right, r.bottom), (0, 0, 2560, 1080));
    }

    #[test]
    fn a_second_monitor_keeps_its_own_origin() {
        let r = fit(rect(2560, 0, 2560, 1080), 16.0 / 9.0);
        assert_eq!(r.left, 2560 + 320);
        assert_eq!(r.bottom - r.top, 1080);
    }

    /// The bars are a window of their own; if CreateWindowExW refuses, the
    /// monitor edge shows desktop instead and there is nothing to notice at
    /// runtime but the picture.
    #[test]
    fn the_backdrop_window_is_created_black_and_monitor_sized() {
        use super::create_backdrop;
        use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyWindow, GetWindowRect};
        let want = rect(0, 0, 2560, 1080);
        // SAFETY: creating a window on this thread; it is destroyed below.
        let h = unsafe { create_backdrop(want) };
        assert!(!h.is_null(), "CreateWindowExW returned null");
        let mut got = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: a live handle created just above, and an out pointer.
        unsafe { GetWindowRect(h, &mut got) };
        assert_eq!(got.right - got.left, 2560);
        assert_eq!(got.bottom - got.top, 1080);
        // SAFETY: our own window, destroyed once.
        unsafe { DestroyWindow(h) };
    }
}

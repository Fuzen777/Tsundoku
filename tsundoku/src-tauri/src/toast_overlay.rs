//! Custom stacking notification overlay window (`TSUN-040`): an opt-in, transparent, borderless,
//! non-focus-stealing always-on-top window anchored above the primary monitor's taskbar. Shown only while custom
//! notifications are enabled, Tsundoku's main window isn't in front, and Windows is not in a full-screen or quiet
//! state (`SHQueryUserNotificationState`).

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tsundoku_core::settings::SettingsStore;
use tsundoku_core::toast_stack::{
    NotificationInput, NotificationTarget, NotificationToast, ToastStack,
};

use crate::appearance;

/// Tauri window label for the custom stacking notifications overlay.
pub const OVERLAY_LABEL: &str = "toast-overlay";

/// Emitted to `"toast-overlay"` whenever active toast cards change.
const TOASTS_CHANGED_EVENT: &str = "toast-notifications-changed";

/// Emitted to `"main"` when the user clicks a toast card to focus and jump to its view.
const NAVIGATE_VIEW_EVENT: &str = "navigate-to-view";

/// Logical dimensions of the overlay window (card width + horizontal shadow gutter).
const OVERLAY_WIDTH_LOGICAL: f64 = 384.0;
const DEFAULT_HEIGHT_LOGICAL: f64 = 120.0;
const MIN_HEIGHT_LOGICAL: f64 = 64.0;
const MAX_HEIGHT_LOGICAL: f64 = 640.0;
const EDGE_MARGIN_LOGICAL: f64 = 12.0;

/// Authoritative overlay display decision derived from the current stack and logical height.
#[derive(Debug, Clone, Copy, PartialEq)]
enum OverlayDisplay {
    Hide,
    Show { height_logical: f64 },
}

struct OverlayState {
    stack: ToastStack,
    height_logical: f64,
}

impl Default for OverlayState {
    fn default() -> Self {
        Self {
            stack: ToastStack::default(),
            height_logical: DEFAULT_HEIGHT_LOGICAL,
        }
    }
}

impl OverlayState {
    fn display(&self) -> OverlayDisplay {
        if self.stack.is_empty() {
            OverlayDisplay::Hide
        } else {
            OverlayDisplay::Show {
                height_logical: self.height_logical,
            }
        }
    }

    fn push(
        &mut self,
        now: Instant,
        input: NotificationInput,
    ) -> (Vec<NotificationToast>, OverlayDisplay) {
        let toasts = self.stack.push(now, input);
        (toasts, self.display())
    }

    fn dismiss(&mut self, id: u64) -> (Vec<NotificationToast>, OverlayDisplay) {
        let toasts = self.stack.dismiss(id);
        if self.stack.is_empty() {
            self.height_logical = DEFAULT_HEIGHT_LOGICAL;
        }
        (toasts, self.display())
    }

    fn resize(&mut self, height: f64) -> OverlayDisplay {
        let clamped = if height.is_finite() {
            height.clamp(0.0, MAX_HEIGHT_LOGICAL)
        } else {
            DEFAULT_HEIGHT_LOGICAL
        };
        if self.stack.is_empty() {
            self.height_logical = DEFAULT_HEIGHT_LOGICAL;
            return OverlayDisplay::Hide;
        }
        if clamped <= 1.0 {
            return OverlayDisplay::Hide;
        }
        self.height_logical = clamped.max(MIN_HEIGHT_LOGICAL);
        OverlayDisplay::Show {
            height_logical: self.height_logical,
        }
    }

    fn clear(&mut self) {
        self.stack.clear();
        self.height_logical = DEFAULT_HEIGHT_LOGICAL;
    }
}

/// Managed state for the active toast stack and the last measured logical overlay height.
#[derive(Default)]
pub struct ToastOverlayState {
    inner: Mutex<OverlayState>,
}

/// Returns whether Windows allows showing non-intrusive notifications right now (suppressing over full-screen D3D
/// games/videos, presentation mode, busy mode, or quiet hours).
pub fn allows_custom_notifications() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::{
            QUNS_ACCEPTS_NOTIFICATIONS, QUNS_APP, SHQueryUserNotificationState,
        };
        // SAFETY: standard Win32 read-only query returning a USER_NOTIFICATION_STATE enum value.
        match unsafe { SHQueryUserNotificationState() } {
            Ok(state) => state == QUNS_ACCEPTS_NOTIFICATIONS || state == QUNS_APP,
            Err(_) => true,
        }
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// Pushes a notification into the custom overlay stack, creating and showing the non-focus-stealing window if needed.
/// Returns `true` when the toast was accepted into the overlay stack.
pub fn push(app: &AppHandle, input: NotificationInput) -> bool {
    if !allows_custom_notifications() {
        return false;
    }
    let Some(state) = app.try_state::<ToastOverlayState>() else {
        return false;
    };
    let _ = state
        .inner
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(Instant::now(), input);
    sync_window(app, true, true);
    true
}

/// Clears all queued custom toasts and destroys the overlay window (called when turning off the setting or on exit).
pub fn clear_and_destroy(app: &AppHandle) {
    if let Some(state) = app.try_state::<ToastOverlayState>() {
        state
            .inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = handle.get_webview_window(OVERLAY_LABEL) {
            let _ = window.destroy();
        }
    });
}

/// Initial toast snapshot fetched when the overlay WebView finishes booting.
#[tauri::command]
pub fn get_toast_notifications(state: State<'_, ToastOverlayState>) -> Vec<NotificationToast> {
    state
        .inner
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .stack
        .snapshot()
}

/// Dismisses one toast card without focusing Tsundoku.
#[tauri::command]
pub fn dismiss_toast_notification(app: AppHandle, state: State<'_, ToastOverlayState>, id: u64) {
    let (toasts, display) = state
        .inner
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .dismiss(id);
    let _ = app.emit_to(OVERLAY_LABEL, TOASTS_CHANGED_EVENT, &toasts);
    if matches!(display, OverlayDisplay::Hide) {
        sync_window(&app, false, false);
    }
}

/// Dismisses a toast, brings Tsundoku's main window to the front, and navigates to its target view.
#[tauri::command]
pub fn open_toast_notification(
    app: AppHandle,
    state: State<'_, ToastOverlayState>,
    id: u64,
    target: NotificationTarget,
) {
    let (toasts, display) = state
        .inner
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .dismiss(id);
    let _ = app.emit_to(OVERLAY_LABEL, TOASTS_CHANGED_EVENT, &toasts);
    if matches!(display, OverlayDisplay::Hide) {
        sync_window(&app, false, false);
    }
    crate::focus_main_window(&app);
    let _ = app.emit_to("main", NAVIGATE_VIEW_EVENT, target);
}

/// Updates the overlay height from its rendered stack container (`ResizeObserver`) and keeps it anchored bottom-right.
#[tauri::command]
pub fn resize_toast_overlay(app: AppHandle, state: State<'_, ToastOverlayState>, height: f64) {
    let _ = state
        .inner
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .resize(height);
    sync_window(&app, false, false);
}

/// Hides the overlay once all exit animations complete and no active toasts remain.
#[tauri::command]
pub fn hide_toast_overlay(app: AppHandle, _state: State<'_, ToastOverlayState>) {
    sync_window(&app, false, false);
}

/// Reconciles the native overlay window on the main thread against the current authoritative `OverlayState`, so an
/// older queued `push` or `resize_toast_overlay` callback can never re-show the window once the stack is empty.
fn sync_window(app: &AppHandle, create_if_needed: bool, emit_snapshot: bool) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(state) = handle.try_state::<ToastOverlayState>() else {
            return;
        };
        let (display, snapshot) = {
            let guard = state.inner.lock().unwrap_or_else(PoisonError::into_inner);
            (
                guard.display(),
                emit_snapshot.then(|| guard.stack.snapshot()),
            )
        };
        match display {
            OverlayDisplay::Hide => {
                if let Some(window) = handle.get_webview_window(OVERLAY_LABEL) {
                    hide_overlay_window(&window);
                }
            }
            OverlayDisplay::Show { height_logical } => {
                let window = if create_if_needed {
                    ensure_window(&handle, height_logical)
                } else {
                    handle.get_webview_window(OVERLAY_LABEL)
                };
                if let Some(window) = window {
                    position_and_show(&window, height_logical);
                }
            }
        }
        if let Some(toasts) = snapshot {
            let _ = handle.emit_to(OVERLAY_LABEL, TOASTS_CHANGED_EVENT, &toasts);
        }
    });
}

fn ensure_window(app: &AppHandle, height_logical: f64) -> Option<WebviewWindow> {
    if let Some(existing) = app.get_webview_window(OVERLAY_LABEL) {
        return Some(existing);
    }
    let url = WebviewUrl::App("index.html?window=toasts".into());
    let window = WebviewWindowBuilder::new(app, OVERLAY_LABEL, url)
        .title("Tsundoku Notifications")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible(false)
        .inner_size(OVERLAY_WIDTH_LOGICAL, height_logical.max(64.0))
        .build()
        .ok()?;
    if let Some(settings) = app.try_state::<Arc<SettingsStore>>() {
        let _ = appearance::apply_theme(&window, settings.get().appearance.theme);
    }
    apply_non_activating_styles(&window);
    Some(window)
}

fn apply_non_activating_styles(window: &WebviewWindow) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{
            GWL_EXSTYLE, GetWindowLongPtrW, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos,
            WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        };
        let Ok(hwnd) = window.hwnd() else {
            return;
        };
        // SAFETY: sets extended window styles on this app's overlay HWND created on the main thread.
        unsafe {
            let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let next = current | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0;
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next as isize);
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
            );
        }
    }
    #[cfg(not(windows))]
    let _ = window;
}

fn hide_overlay_window(window: &WebviewWindow) {
    #[cfg(windows)]
    {
        if let Ok(hwnd) = window.hwnd() {
            hide_hwnd(hwnd);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window.hide();
    }
}

#[cfg(windows)]
fn hide_hwnd(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SW_HIDE, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        SetWindowPos, ShowWindow,
    };
    // SAFETY: `ensure_window` builds with `.visible(false)` and `position_and_show` shows via Win32
    // `SetWindowPos(..., SWP_SHOWWINDOW)`, leaving `tao`'s cached `WindowFlags::VISIBLE` false so `window.hide()`
    // returns early as a no-op; calling `window.show()`/`window.hide()` would also let `tao` overwrite `GWL_EXSTYLE`
    // and strip `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`. Hiding the HWND directly clears `WS_VISIBLE` immediately.
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

fn position_and_show(window: &WebviewWindow, height_logical: f64) {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::RECT;
        use windows::Win32::UI::HiDpi::GetDpiForWindow;
        use windows::Win32::UI::WindowsAndMessaging::{
            HWND_TOPMOST, SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_SHOWWINDOW,
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetWindowPos, SystemParametersInfoW,
            USER_DEFAULT_SCREEN_DPI,
        };
        let Ok(hwnd) = window.hwnd() else {
            return;
        };
        // SAFETY: queries primary work area and positions this app's non-activating overlay HWND.
        unsafe {
            let mut work_area = RECT::default();
            if SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some((&mut work_area as *mut RECT).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
            .is_err()
            {
                return;
            }
            let dpi = match GetDpiForWindow(hwnd) {
                0 => USER_DEFAULT_SCREEN_DPI,
                dpi => dpi,
            };
            let scale = f64::from(dpi) / f64::from(USER_DEFAULT_SCREEN_DPI);
            let (x, y, width, height) = compute_overlay_rect(
                WorkArea {
                    left: work_area.left,
                    top: work_area.top,
                    right: work_area.right,
                    bottom: work_area.bottom,
                },
                (OVERLAY_WIDTH_LOGICAL * scale).round() as i32,
                (height_logical.max(64.0) * scale).round() as i32,
                (EDGE_MARGIN_LOGICAL * scale).round() as i32,
            );
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
    #[cfg(not(windows))]
    let _ = (window, height_logical);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WorkArea {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

/// Anchors a `width_px x height_px` overlay cleanly inside the bottom-right corner of `work_area` with `margin_px`
/// inset, clamping size/position if the work area is smaller than the overlay.
fn compute_overlay_rect(
    work_area: WorkArea,
    width_px: i32,
    height_px: i32,
    margin_px: i32,
) -> (i32, i32, i32, i32) {
    let available_w = (work_area.right - work_area.left - margin_px * 2).max(120);
    let available_h = (work_area.bottom - work_area.top - margin_px * 2).max(64);
    let width = width_px.min(available_w);
    let height = height_px.min(available_h);
    let x = work_area.right - margin_px - width;
    let y = work_area.bottom - margin_px - height;
    (x, y, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tsundoku_core::toast_stack::{NotificationKind, NotificationTarget};

    fn sample_notification(body: &str) -> NotificationInput {
        NotificationInput::info(
            NotificationKind::AddedToPending,
            NotificationTarget::Pending,
            "Added to Pending",
            body,
        )
    }

    #[test]
    fn anchors_bottom_right_inside_work_area_and_clamps_to_small_screens() {
        let area = WorkArea {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        };
        assert_eq!(
            compute_overlay_rect(area, 384, 220, 12),
            (1524, 800, 384, 220)
        );

        let tiny = WorkArea {
            left: 0,
            top: 0,
            right: 320,
            bottom: 240,
        };
        assert_eq!(compute_overlay_rect(tiny, 384, 600, 12), (12, 12, 296, 216));
    }

    #[test]
    fn empty_stack_resize_hides_even_with_non_zero_height() {
        let mut state = OverlayState::default();
        assert_eq!(state.display(), OverlayDisplay::Hide);

        assert_eq!(state.resize(24.0), OverlayDisplay::Hide);
        assert_eq!(state.display(), OverlayDisplay::Hide);
        assert_eq!(state.height_logical, DEFAULT_HEIGHT_LOGICAL);
    }

    #[test]
    fn dismiss_last_toast_hides_and_resets_height_and_rejects_stale_resizes() {
        let mut state = OverlayState::default();
        let (toasts, display) = state.push(Instant::now(), sample_notification("First"));
        assert_eq!(toasts.len(), 1);
        assert_eq!(
            display,
            OverlayDisplay::Show {
                height_logical: DEFAULT_HEIGHT_LOGICAL,
            }
        );

        assert_eq!(
            state.resize(112.0),
            OverlayDisplay::Show {
                height_logical: 112.0,
            }
        );

        let (remaining, after_dismiss) = state.dismiss(toasts[0].id);
        assert!(remaining.is_empty());
        assert_eq!(after_dismiss, OverlayDisplay::Hide);
        assert_eq!(state.display(), OverlayDisplay::Hide);
        assert_eq!(state.height_logical, DEFAULT_HEIGHT_LOGICAL);

        assert_eq!(state.resize(24.0), OverlayDisplay::Hide);
        assert_eq!(state.resize(112.0), OverlayDisplay::Hide);
        assert_eq!(state.display(), OverlayDisplay::Hide);
    }

    #[test]
    fn non_empty_resize_clamps_height_and_hides_zero_height() {
        let mut state = OverlayState::default();
        let _ = state.push(Instant::now(), sample_notification("First"));

        assert_eq!(
            state.resize(40.0),
            OverlayDisplay::Show {
                height_logical: MIN_HEIGHT_LOGICAL,
            }
        );
        assert_eq!(
            state.resize(200.0),
            OverlayDisplay::Show {
                height_logical: 200.0,
            }
        );
        assert_eq!(
            state.resize(9999.0),
            OverlayDisplay::Show {
                height_logical: MAX_HEIGHT_LOGICAL,
            }
        );
        assert_eq!(state.resize(0.0), OverlayDisplay::Hide);
    }

    #[test]
    fn push_after_dismiss_starts_from_default_height() {
        let mut state = OverlayState::default();
        let (first, _) = state.push(Instant::now(), sample_notification("First"));
        let _ = state.resize(260.0);
        let _ = state.dismiss(first[0].id);

        let (second, display) = state.push(Instant::now(), sample_notification("Second"));
        assert_eq!(second.len(), 1);
        assert_eq!(
            display,
            OverlayDisplay::Show {
                height_logical: DEFAULT_HEIGHT_LOGICAL,
            }
        );
    }

    #[cfg(windows)]
    #[test]
    fn win32_show_and_hide_toggles_visibility_and_preserves_exstyle() {
        use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, GWL_EXSTYLE, GWL_STYLE,
            GetWindowLongPtrW, HWND_TOPMOST, IsWindowVisible, RegisterClassExW, SWP_NOACTIVATE,
            SWP_SHOWWINDOW, SetWindowPos, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
            WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
        };
        use windows::core::{PCWSTR, w};

        unsafe extern "system" fn test_wnd_proc(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            // SAFETY: delegates directly to Windows' default window procedure inside our test HWND.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }

        struct HwndGuard(HWND);
        impl Drop for HwndGuard {
            fn drop(&mut self) {
                // SAFETY: destroys the test window owned by this test before returning.
                unsafe {
                    let _ = DestroyWindow(self.0);
                }
            }
        }

        const TEST_CLASS: PCWSTR = w!("TSUNDOKU_TOAST_OVERLAY_TEST");
        // SAFETY: registers a minimal dummy class and creates a non-redirected, non-activating popup HWND for testing.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None).expect("module handle");
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(test_wnd_proc),
                hInstance: instance.into(),
                lpszClassName: TEST_CLASS,
                ..Default::default()
            };
            let _ = RegisterClassExW(&class);
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP,
                TEST_CLASS,
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance.into()),
                None,
            )
            .expect("create test overlay HWND")
        };
        let _guard = HwndGuard(hwnd);

        // SAFETY: read-only Win32 visibility/style queries and SetWindowPos on our owned test HWND.
        unsafe {
            assert!(!IsWindowVisible(hwnd).as_bool());

            SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                1,
                1,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
            .expect("show test HWND");
            assert!(IsWindowVisible(hwnd).as_bool());

            hide_hwnd(hwnd);
            assert!(!IsWindowVisible(hwnd).as_bool());
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
            assert_eq!(style & WS_VISIBLE.0, 0);
            let expected_ex = WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0;
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            assert_eq!(ex_style & expected_ex, expected_ex);

            SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                1,
                1,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
            .expect("re-show test HWND");
            assert!(IsWindowVisible(hwnd).as_bool());
        }
    }
}

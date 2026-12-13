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
const MAX_HEIGHT_LOGICAL: f64 = 640.0;
const EDGE_MARGIN_LOGICAL: f64 = 12.0;

/// Managed state for the active toast stack and the last measured logical overlay height.
pub struct ToastOverlayState {
    stack: Mutex<ToastStack>,
    height_logical: Mutex<f64>,
}

impl Default for ToastOverlayState {
    fn default() -> Self {
        Self {
            stack: Mutex::new(ToastStack::default()),
            height_logical: Mutex::new(DEFAULT_HEIGHT_LOGICAL),
        }
    }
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
pub fn push(app: &AppHandle, input: NotificationInput) {
    if !allows_custom_notifications() {
        return;
    }
    let Some(state) = app.try_state::<ToastOverlayState>() else {
        return;
    };
    let toasts = state
        .stack
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(Instant::now(), input);
    let height = *state
        .height_logical
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(window) = ensure_window(&handle, height) else {
            return;
        };
        position_and_show(&window, height);
        let _ = handle.emit_to(OVERLAY_LABEL, TOASTS_CHANGED_EVENT, &toasts);
    });
}

/// Clears all queued custom toasts and destroys the overlay window (called when turning off the setting or on exit).
pub fn clear_and_destroy(app: &AppHandle) {
    if let Some(state) = app.try_state::<ToastOverlayState>() {
        state
            .stack
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        *state
            .height_logical
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = DEFAULT_HEIGHT_LOGICAL;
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
        .stack
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .snapshot()
}

/// Dismisses one toast card without focusing Tsundoku.
#[tauri::command]
pub fn dismiss_toast_notification(app: AppHandle, state: State<'_, ToastOverlayState>, id: u64) {
    let toasts = state
        .stack
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .dismiss(id);
    let _ = app.emit_to(OVERLAY_LABEL, TOASTS_CHANGED_EVENT, &toasts);
}

/// Dismisses a toast, brings Tsundoku's main window to the front, and navigates to its target view.
#[tauri::command]
pub fn open_toast_notification(
    app: AppHandle,
    state: State<'_, ToastOverlayState>,
    id: u64,
    target: NotificationTarget,
) {
    let toasts = state
        .stack
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .dismiss(id);
    let _ = app.emit_to(OVERLAY_LABEL, TOASTS_CHANGED_EVENT, &toasts);
    if toasts.is_empty() {
        hide_window(&app);
    }
    crate::focus_main_window(&app);
    let _ = app.emit_to("main", NAVIGATE_VIEW_EVENT, target);
}

/// Updates the overlay height from its rendered stack container (`ResizeObserver`) and keeps it anchored bottom-right.
#[tauri::command]
pub fn resize_toast_overlay(app: AppHandle, state: State<'_, ToastOverlayState>, height: f64) {
    let clamped = if height.is_finite() {
        height.clamp(0.0, MAX_HEIGHT_LOGICAL)
    } else {
        DEFAULT_HEIGHT_LOGICAL
    };
    let is_empty = state
        .stack
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_empty();
    if clamped <= 1.0 && is_empty {
        *state
            .height_logical
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = DEFAULT_HEIGHT_LOGICAL;
        hide_window(&app);
        return;
    }
    let next_height = clamped.max(64.0);
    *state
        .height_logical
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = next_height;
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = handle.get_webview_window(OVERLAY_LABEL) {
            position_and_show(&window, next_height);
        }
    });
}

/// Hides the overlay once all exit animations complete and no active toasts remain.
#[tauri::command]
pub fn hide_toast_overlay(app: AppHandle, state: State<'_, ToastOverlayState>) {
    let empty = state
        .stack
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_empty();
    if empty {
        hide_window(&app);
    }
}

fn hide_window(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = handle.get_webview_window(OVERLAY_LABEL) {
            let _ = window.hide();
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
}

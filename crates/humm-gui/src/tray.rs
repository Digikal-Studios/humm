//! OS system tray for minimize/close-to-tray (Buzz `system_tray.py`).

use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// A live tray icon with Show and Quit.
pub struct AppTray {
    _icon: TrayIcon,
    show_id: tray_icon::menu::MenuId,
    quit_id: tray_icon::menu::MenuId,
}

/// What the user asked the tray to do this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    /// Restore the main window.
    Show,
    /// Quit the application.
    Quit,
}

/// Whether a tray host can show the icon and the Show/Quit menu.
///
/// Buzz hides only when `QSystemTrayIcon.isSystemTrayAvailable()` is true.
/// On Linux, `tray-icon` 0.21 reports success even when no StatusNotifier
/// host is present, so this checks the session bus for a registered host.
pub fn tray_host_available() -> bool {
    #[cfg(target_os = "linux")]
    {
        linux_status_notifier_host_available()
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

impl AppTray {
    /// Creates the tray icon. Returns `None` when the platform tray is unavailable.
    pub fn new(show: &str, quit: &str) -> Option<Self> {
        // tray-icon on Linux builds a GTK menu. Without gtk::init that path
        // panics, and `.ok()` does not catch a panic.
        let built =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| Self::build(show, quit)));
        match built {
            Ok(tray) => tray,
            Err(_) => {
                log::error!("system tray creation panicked; leaving the window visible");
                None
            }
        }
    }

    fn build(show: &str, quit: &str) -> Option<Self> {
        #[cfg(target_os = "linux")]
        {
            if !ensure_linux_gtk() {
                warn_tray_unavailable("GTK could not be initialized");
                return None;
            }
            if !linux_status_notifier_host_available() {
                warn_tray_unavailable("no StatusNotifier host can show the tray icon");
                return None;
            }
        }
        let menu = Menu::new();
        let show_item = MenuItem::new(show, true, None);
        let quit_item = MenuItem::new(quit, true, None);
        menu.append(&show_item).ok()?;
        menu.append(&quit_item).ok()?;
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("humm")
            .with_icon(app_icon()?)
            .build()
            .ok()?;
        Some(Self {
            _icon: icon,
            show_id: show_item.id().clone(),
            quit_id: quit_item.id().clone(),
        })
    }

    /// Drains pending tray and menu events.
    pub fn poll(&self) -> Option<TrayAction> {
        pump_linux_gtk();
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if matches!(
                event,
                TrayIconEvent::Click { .. } | TrayIconEvent::DoubleClick { .. }
            ) {
                return Some(TrayAction::Show);
            }
        }
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.show_id {
                return Some(TrayAction::Show);
            }
            if event.id == self.quit_id {
                return Some(TrayAction::Quit);
            }
        }
        None
    }
}

#[cfg(target_os = "linux")]
fn ensure_linux_gtk() -> bool {
    if gtk::is_initialized_main_thread() {
        return true;
    }
    if gtk::is_initialized() {
        warn_tray_unavailable("GTK was initialized on another thread");
        return false;
    }
    gtk::init().is_ok()
}

#[cfg(target_os = "linux")]
fn warn_tray_unavailable(reason: &str) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static WARNED: AtomicBool = AtomicBool::new(false);
    if !WARNED.swap(true, Ordering::Relaxed) {
        log::warn!("system tray unavailable: {reason}");
    }
}

/// StatusNotifierWatcher is the Linux host `tray-icon` / libappindicator uses.
/// A missing watcher, or a watcher with no registered host, cannot show the
/// icon, matching Buzz's `isSystemTrayAvailable()` hide guard.
#[cfg(target_os = "linux")]
fn linux_status_notifier_host_available() -> bool {
    use gtk::gio::prelude::*;
    use gtk::glib;

    const WATCHER: &str = "org.kde.StatusNotifierWatcher";
    const WATCHER_PATH: &str = "/StatusNotifierWatcher";
    const TIMEOUT_MS: i32 = 500;

    let Ok(connection) =
        gtk::gio::bus_get_sync(gtk::gio::BusType::Session, gtk::gio::Cancellable::NONE)
    else {
        return false;
    };
    let name_owned = connection
        .call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "NameHasOwner",
            Some(&(WATCHER,).to_variant()),
            None,
            gtk::gio::DBusCallFlags::NO_AUTO_START,
            TIMEOUT_MS,
            gtk::gio::Cancellable::NONE,
        )
        .ok()
        .and_then(|reply| reply.get::<(bool,)>())
        .map(|(owned,)| owned)
        .unwrap_or(false);
    if !name_owned {
        return false;
    }
    connection
        .call_sync(
            Some(WATCHER),
            WATCHER_PATH,
            "org.freedesktop.DBus.Properties",
            "Get",
            Some(&(WATCHER, "IsStatusNotifierHostRegistered").to_variant()),
            glib::VariantTy::new("(v)").ok(),
            gtk::gio::DBusCallFlags::NO_AUTO_START,
            TIMEOUT_MS,
            gtk::gio::Cancellable::NONE,
        )
        .ok()
        .and_then(|reply| variant_bool(&reply.child_value(0)))
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn variant_bool(value: &gtk::glib::Variant) -> Option<bool> {
    value
        .get::<bool>()
        .or_else(|| value.as_variant().and_then(|inner| inner.get::<bool>()))
}

#[cfg(target_os = "linux")]
fn pump_linux_gtk() {
    if !gtk::is_initialized_main_thread() {
        return;
    }
    while gtk::events_pending() {
        gtk::main_iteration_do(false);
    }
}

#[cfg(not(target_os = "linux"))]
fn pump_linux_gtk() {}

fn app_icon() -> Option<Icon> {
    let size = 32u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let dx = x as i32 - 16;
            let dy = y as i32 - 16;
            let inside = dx * dx + dy * dy <= 14 * 14;
            let i = ((y * size + x) * 4) as usize;
            if inside {
                rgba[i] = 0x2f;
                rgba[i + 1] = 0x6f;
                rgba[i + 2] = 0xed;
                rgba[i + 3] = 0xff;
            }
        }
    }
    Icon::from_rgba(rgba, size, size).ok()
}

#[cfg(test)]
mod tests {
    use super::{AppTray, tray_host_available};

    #[test]
    fn creating_the_tray_does_not_panic() {
        // A display does not guarantee a tray host, and a cargo test thread
        // may not be the GTK main thread. Returning None is a valid fallback.
        let _tray = AppTray::new("Show", "Quit");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_tray_stays_unavailable_without_a_status_notifier_host() {
        if tray_host_available() {
            return;
        }
        assert!(
            AppTray::new("Show", "Quit").is_none(),
            "Linux tray creation must fail when no StatusNotifier host can show the icon"
        );
    }
}

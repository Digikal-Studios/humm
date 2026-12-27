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

/// Result of trying to create the tray icon.
pub enum TrayCreate {
    /// The icon exists and can restore or quit.
    Ready(AppTray),
    /// No host can show the icon yet. Retry later; do not hide the window.
    NoHost,
    /// Creation failed while a host was present. Do not retry every frame.
    Failed,
}

/// Whether a tray host can show the icon and the Show/Quit menu.
///
/// On Linux this is true when a StatusNotifier host is registered, or when an
/// XEmbed tray manager owns `_NET_SYSTEM_TRAY_S*` and GTK is on the X11
/// backend. `tray-icon` / libappindicator falls back to a `GtkStatusIcon` on
/// that classic tray. The result is cached briefly so the UI thread does not
/// hit D-Bus every frame.
pub fn tray_host_available() -> bool {
    #[cfg(target_os = "linux")]
    {
        linux_tray_host_available(true)
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

impl AppTray {
    /// Creates the tray icon. Returns `None` when the platform tray is unavailable.
    pub fn new(show: &str, quit: &str) -> Option<Self> {
        match Self::create(show, quit) {
            TrayCreate::Ready(tray) => Some(tray),
            TrayCreate::NoHost | TrayCreate::Failed => None,
        }
    }

    /// Creates the tray icon and reports whether a later retry can succeed.
    pub fn create(show: &str, quit: &str) -> TrayCreate {
        // tray-icon on Linux builds a GTK menu. Without gtk::init that path
        // panics, and `.ok()` does not catch a panic.
        let built =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| Self::build(show, quit)));
        match built {
            Ok(created) => created,
            Err(_) => {
                log::error!("system tray creation panicked; leaving the window visible");
                TrayCreate::Failed
            }
        }
    }

    fn build(show: &str, quit: &str) -> TrayCreate {
        #[cfg(target_os = "linux")]
        {
            if !ensure_linux_gtk() {
                warn_tray_unavailable("GTK could not be initialized");
                return TrayCreate::Failed;
            }
            if !linux_tray_host_available(false) {
                warn_tray_unavailable("no tray host can show the tray icon");
                return TrayCreate::NoHost;
            }
        }
        let menu = Menu::new();
        let show_item = MenuItem::new(show, true, None);
        let quit_item = MenuItem::new(quit, true, None);
        if menu.append(&show_item).is_err() || menu.append(&quit_item).is_err() {
            return TrayCreate::Failed;
        }
        let Some(icon_image) = app_icon() else {
            return TrayCreate::Failed;
        };
        let Ok(icon) = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("humm")
            .with_icon(icon_image)
            .build()
        else {
            return TrayCreate::Failed;
        };
        TrayCreate::Ready(Self {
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

/// Linux restore path: a registered StatusNotifier host, or an XEmbed tray
/// that libappindicator can dock a fallback `GtkStatusIcon` onto on X11.
#[cfg(target_os = "linux")]
fn linux_tray_host_available(use_cache: bool) -> bool {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    const TTL: Duration = Duration::from_millis(500);
    static CACHE: Mutex<Option<(Instant, bool)>> = Mutex::new(None);

    if use_cache {
        let cache = CACHE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((checked_at, value)) = *cache
            && checked_at.elapsed() < TTL
        {
            return value;
        }
    }

    let value = linux_status_notifier_host_available() || linux_xembed_tray_available();
    let mut cache = CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *cache = Some((Instant::now(), value));
    value
}

/// StatusNotifierWatcher is the Linux host `tray-icon` / libappindicator prefers.
/// A missing watcher, or a watcher with no registered host, cannot show an
/// indicator icon. XEmbed fallback is checked separately.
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

/// True when an XEmbed system-tray manager owns the screen selection.
/// libappindicator docks a `GtkStatusIcon` there when no StatusNotifier host
/// is registered, which is a restore path with a working Show/Quit menu.
/// `GtkStatusIcon` cannot embed on the Wayland GTK backend, even if
/// `DISPLAY` is set and an XEmbed tray manager is running on XWayland.
#[cfg(target_os = "linux")]
fn linux_xembed_tray_available() -> bool {
    use x11rb::protocol::xproto::ConnectionExt;

    if !linux_gtk_backend_is_x11() {
        return false;
    }
    if std::env::var_os("DISPLAY").is_none() {
        return false;
    }
    let Ok((conn, screen_num)) = x11rb::connect(None) else {
        return false;
    };
    let atom_name = format!("_NET_SYSTEM_TRAY_S{screen_num}");
    let Ok(atom_cookie) = conn.intern_atom(false, atom_name.as_bytes()) else {
        return false;
    };
    let Ok(atom_reply) = atom_cookie.reply() else {
        return false;
    };
    if atom_reply.atom == x11rb::NONE {
        return false;
    }
    conn.get_selection_owner(atom_reply.atom)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|reply| reply.owner != x11rb::NONE)
        .unwrap_or(false)
}

/// XEmbed fallback is an X11 GTK path. A Wayland GTK display cannot show
/// the `GtkStatusIcon` restore menu.
#[cfg(target_os = "linux")]
fn linux_gtk_backend_is_x11() -> bool {
    use gtk::gdk::prelude::*;

    if !gtk::is_initialized() && gtk::init().is_err() {
        return false;
    }
    if !gtk::is_initialized_main_thread() {
        return false;
    }
    gtk::gdk::Display::default()
        .map(|display| display.backend().is_x11())
        .unwrap_or(false)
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
    use super::AppTray;

    #[test]
    fn creating_the_tray_does_not_panic() {
        // A display does not guarantee a tray host, and a cargo test thread
        // may not be the GTK main thread. Returning None is a valid fallback.
        let _tray = AppTray::new("Show", "Quit");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_tray_stays_unavailable_without_a_restore_path() {
        if super::tray_host_available() {
            return;
        }
        assert!(
            AppTray::new("Show", "Quit").is_none(),
            "Linux tray creation must fail when no tray host can show the icon"
        );
    }
}

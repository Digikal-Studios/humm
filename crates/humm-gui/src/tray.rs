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

impl AppTray {
    /// Creates the tray icon. Returns `None` when the platform tray is unavailable.
    pub fn new(show: &str, quit: &str) -> Option<Self> {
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

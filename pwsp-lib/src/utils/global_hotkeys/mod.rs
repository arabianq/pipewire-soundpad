mod evdev;
mod portal;

use crate::{
    types::config::{ActiveHotkeyBackend, HotkeyBackend},
    utils::daemon::with_daemon_config,
};
use std::{
    collections::HashMap,
    sync::{OnceLock, RwLock},
};
use tokio::{
    sync::{mpsc, oneshot},
    task::JoinHandle,
};

enum ManagerCommand {
    ReloadBackend(HotkeyBackend),
    SyncShortcuts,
    ConfigureShortcuts {
        parent_window: Option<String>,
        reply: oneshot::Sender<Result<(), String>>,
    },
}

enum RunningBackend {
    None,
    Portal(portal::PortalHandle),
    Evdev(Vec<JoinHandle<()>>),
}

impl RunningBackend {
    fn stop(&mut self) {
        match std::mem::replace(self, RunningBackend::None) {
            RunningBackend::None => {}
            RunningBackend::Portal(handle) => {
                handle.task.abort();
            }
            RunningBackend::Evdev(handles) => {
                for handle in handles {
                    handle.abort();
                }
            }
        }
    }
}

static ACTIVE_BACKEND: OnceLock<RwLock<ActiveHotkeyBackend>> = OnceLock::new();
static PORTAL_TRIGGERS: OnceLock<RwLock<HashMap<String, String>>> = OnceLock::new();
static MANAGER_TX: OnceLock<mpsc::UnboundedSender<ManagerCommand>> = OnceLock::new();

fn set_active_backend(backend: ActiveHotkeyBackend) {
    let lock = ACTIVE_BACKEND.get_or_init(|| RwLock::new(ActiveHotkeyBackend::None));
    if let Ok(mut guard) = lock.write() {
        *guard = backend;
    }
}

fn set_portal_triggers(triggers: HashMap<String, String>) {
    let lock = PORTAL_TRIGGERS.get_or_init(|| RwLock::new(HashMap::new()));
    if let Ok(mut guard) = lock.write() {
        *guard = triggers;
    }
}

pub fn active_backend() -> ActiveHotkeyBackend {
    ACTIVE_BACKEND
        .get_or_init(|| RwLock::new(ActiveHotkeyBackend::None))
        .read()
        .map(|g| *g)
        .unwrap_or(ActiveHotkeyBackend::None)
}

pub fn portal_triggers() -> HashMap<String, String> {
    PORTAL_TRIGGERS
        .get_or_init(|| RwLock::new(HashMap::new()))
        .read()
        .map(|g| g.clone())
        .unwrap_or_default()
}

pub fn notify_shortcuts_changed() {
    if let Some(tx) = MANAGER_TX.get() {
        let _ = tx.send(ManagerCommand::SyncShortcuts);
    }
}

pub fn notify_backend_changed(mode: HotkeyBackend) {
    if let Some(tx) = MANAGER_TX.get() {
        let _ = tx.send(ManagerCommand::ReloadBackend(mode));
    }
}

pub async fn configure_shortcuts(parent_window: Option<String>) -> Result<(), String> {
    let Some(tx) = MANAGER_TX.get() else {
        return Err("Global hotkey manager is not running".to_string());
    };
    let (reply_tx, reply_rx) = oneshot::channel();
    tx.send(ManagerCommand::ConfigureShortcuts {
        parent_window,
        reply: reply_tx,
    })
    .map_err(|_| "Global hotkey manager channel closed".to_string())?;

    reply_rx
        .await
        .map_err(|_| "Global hotkey manager dropped reply".to_string())?
}

async fn start_backend(mode: HotkeyBackend) -> RunningBackend {
    set_portal_triggers(HashMap::new());

    match mode {
        HotkeyBackend::Disabled => {
            println!("Global hotkeys: disabled by configuration");
            set_active_backend(ActiveHotkeyBackend::None);
            RunningBackend::None
        }
        HotkeyBackend::Portal => match portal::start(set_portal_triggers).await {
            Ok(handle) => {
                set_active_backend(ActiveHotkeyBackend::Portal);
                RunningBackend::Portal(handle)
            }
            Err(err) => {
                eprintln!("Global hotkeys: portal backend failed: {err}");
                set_active_backend(ActiveHotkeyBackend::None);
                RunningBackend::None
            }
        },
        HotkeyBackend::Evdev => match evdev::start() {
            Ok(handles) => {
                set_active_backend(ActiveHotkeyBackend::Evdev);
                RunningBackend::Evdev(handles)
            }
            Err(err) => {
                eprintln!("Global hotkeys: evdev backend failed: {err}");
                set_active_backend(ActiveHotkeyBackend::None);
                RunningBackend::None
            }
        },
        HotkeyBackend::Auto => match portal::start(set_portal_triggers).await {
            Ok(handle) => {
                set_active_backend(ActiveHotkeyBackend::Portal);
                RunningBackend::Portal(handle)
            }
            Err(portal_err) => {
                eprintln!(
                    "Global hotkeys: portal unavailable ({portal_err}), falling back to evdev"
                );
                match evdev::start() {
                    Ok(handles) => {
                        set_active_backend(ActiveHotkeyBackend::Evdev);
                        RunningBackend::Evdev(handles)
                    }
                    Err(evdev_err) => {
                        eprintln!("Global hotkeys: evdev fallback failed: {evdev_err}");
                        set_active_backend(ActiveHotkeyBackend::None);
                        RunningBackend::None
                    }
                }
            }
        },
    }
}

pub async fn start_global_hotkey_listener() {
    let (tx, mut rx) = mpsc::unbounded_channel::<ManagerCommand>();
    if MANAGER_TX.set(tx).is_err() {
        return;
    }

    let initial_mode = with_daemon_config(|c| c.hotkey_backend);
    let mut running = start_backend(initial_mode).await;

    while let Some(cmd) = rx.recv().await {
        match cmd {
            ManagerCommand::ReloadBackend(mode) => {
                running.stop();
                running = start_backend(mode).await;
            }
            ManagerCommand::SyncShortcuts => {
                if let RunningBackend::Portal(handle) = &running {
                    let _ = handle.cmd_tx.send(portal::PortalCommand::Sync);
                }
            }
            ManagerCommand::ConfigureShortcuts {
                parent_window,
                reply,
            } => {
                if let RunningBackend::Portal(handle) = &running {
                    let _ = handle.cmd_tx.send(portal::PortalCommand::Configure {
                        parent_window,
                        reply,
                    });
                } else {
                    let _ = reply.send(Err(
                        "XDG Desktop Portal global shortcuts backend is not active".to_string(),
                    ));
                }
            }
        }
    }
}

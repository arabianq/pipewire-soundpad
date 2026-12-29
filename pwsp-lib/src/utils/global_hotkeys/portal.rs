use crate::{types::config::HotkeyConfig, utils::commands::parse_command};
use ashpd::{
    AppID, WindowIdentifier,
    desktop::{
        CreateSessionOptions, Session,
        global_shortcuts::{
            BindShortcutsOptions, ConfigureShortcutsOptions, GlobalShortcuts, ListShortcutsOptions,
            NewShortcut, Shortcut,
        },
    },
};
use futures_util::StreamExt;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    str::FromStr,
};
use tokio::{
    sync::{mpsc, oneshot},
    task::JoinHandle,
};

const APP_ID: &str = "ru.arabianq.pwsp";

pub enum PortalCommand {
    Sync,
    Configure {
        parent_window: Option<String>,
        reply: oneshot::Sender<Result<(), String>>,
    },
}

pub struct PortalHandle {
    pub cmd_tx: mpsc::UnboundedSender<PortalCommand>,
    pub task: JoinHandle<()>,
}

/// Convert a PWSP chord string (e.g. `"Ctrl+Alt+Shift+Super+A"`, `"Ctrl+F1"`)
/// into the XDG Shortcuts Specification format (`"CTRL+ALT+SHIFT+LOGO+a"`, `"CTRL+F1"`).
pub fn chord_to_xdg_trigger(chord: &str) -> Option<String> {
    let parts: Vec<&str> = chord.split('+').collect();
    if parts.len() < 2 {
        return None;
    }

    let mut xdg_parts = Vec::with_capacity(parts.len());
    for &modifier in &parts[..parts.len() - 1] {
        let mapped = match modifier {
            "Ctrl" => "CTRL",
            "Alt" => "ALT",
            "Shift" => "SHIFT",
            "Super" => "LOGO",
            _ => return None,
        };
        xdg_parts.push(mapped.to_string());
    }

    let key = parts[parts.len() - 1];
    let xdg_key = if key.len() == 1
        && key
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
    {
        key.to_ascii_lowercase()
    } else if key.starts_with('F') && key.len() > 1 && key[1..].chars().all(|c| c.is_ascii_digit())
    {
        key.to_string()
    } else {
        return None;
    };

    xdg_parts.push(xdg_key);
    Some(xdg_parts.join("+"))
}

fn parse_window_identifier(raw: Option<&str>) -> Option<WindowIdentifier> {
    let raw = raw?.trim();
    if let Some(handle) = raw.strip_prefix("wayland:")
        && !handle.is_empty()
    {
        return Some(WindowIdentifier::from_xdg_foreign_exported(
            handle.to_string(),
        ));
    } else if let Some(xid_hex) = raw.strip_prefix("x11:")
        && let Ok(xid) = std::os::raw::c_ulong::from_str_radix(xid_hex.trim_start_matches("0x"), 16)
    {
        return Some(WindowIdentifier::from_xid(xid));
    }
    None
}

fn build_new_shortcuts(config: &HotkeyConfig) -> Vec<NewShortcut> {
    config
        .slots
        .iter()
        .map(|slot| {
            let mut shortcut = NewShortcut::new(&slot.slot, slot.description());
            if let Some(chord) = &slot.key_chord
                && let Some(trigger) = chord_to_xdg_trigger(chord)
            {
                shortcut = shortcut.preferred_trigger(trigger.as_str());
            }
            shortcut
        })
        .collect()
}

fn shortcuts_to_trigger_map(shortcuts: &[Shortcut]) -> HashMap<String, String> {
    shortcuts
        .iter()
        .map(|s| (s.id().to_string(), s.trigger_description().to_string()))
        .collect()
}

async fn register_host_app_if_needed() {
    if Path::new("/.flatpak-info").exists() {
        return;
    }

    if let Ok(app_id) = AppID::from_str(APP_ID)
        && let Err(err) = ashpd::register_host_app(app_id).await
    {
        eprintln!(
            "Global hotkeys (portal): failed to register host app_id '{}': {}",
            APP_ID, err
        );
    }
}

async fn has_unbound_slots(
    portal: &GlobalShortcuts,
    session: &Session<GlobalShortcuts>,
) -> bool {
    let Ok(config) = HotkeyConfig::load() else {
        return false;
    };
    if config.slots.is_empty() {
        return false;
    }
    let Ok(req) = portal
        .list_shortcuts(session, ListShortcutsOptions::default())
        .await
    else {
        return true;
    };
    let Ok(listed) = req.response() else {
        return true;
    };
    let bound_ids: HashSet<&str> = listed.shortcuts().iter().map(|s| s.id()).collect();
    config
        .slots
        .iter()
        .any(|slot| !bound_ids.contains(slot.slot.as_str()))
}

async fn bind_config_shortcuts(
    portal: &GlobalShortcuts,
    session: &Session<GlobalShortcuts>,
    config: &HotkeyConfig,
    identifier: Option<&WindowIdentifier>,
) -> Result<Vec<Shortcut>, String> {
    let shortcuts = build_new_shortcuts(config);
    let response = portal
        .bind_shortcuts(
            session,
            &shortcuts,
            identifier,
            BindShortcutsOptions::default(),
        )
        .await
        .map_err(|e| format!("BindShortcuts failed: {e}"))?
        .response()
        .map_err(|e| format!("BindShortcuts response error: {e}"))?;

    Ok(response.shortcuts().to_vec())
}

pub async fn start(
    on_triggers_updated: impl Fn(HashMap<String, String>) + Send + Sync + 'static,
) -> Result<PortalHandle, String> {
    register_host_app_if_needed().await;

    let portal = GlobalShortcuts::new()
        .await
        .map_err(|e| format!("GlobalShortcuts portal unavailable: {e}"))?;

    let session = portal
        .create_session(CreateSessionOptions::default())
        .await
        .map_err(|e| format!("CreateSession failed: {e}"))?;

    let listed = portal
        .list_shortcuts(&session, ListShortcutsOptions::default())
        .await
        .map_err(|e| format!("ListShortcuts failed: {e}"))?
        .response()
        .map_err(|e| format!("ListShortcuts response error: {e}"))?;

    let listed_shortcuts = listed.shortcuts();
    on_triggers_updated(shortcuts_to_trigger_map(listed_shortcuts));

    let mut activated_stream = portal
        .receive_activated()
        .await
        .map_err(|e| format!("receive_activated failed: {e}"))?;
    let mut changed_stream = portal
        .receive_shortcuts_changed()
        .await
        .map_err(|e| format!("receive_shortcuts_changed failed: {e}"))?;

    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<PortalCommand>();

    println!("Global hotkeys (portal): connected (v{})", portal.version());

    let task = tokio::spawn(async move {
        let mut session = session;

        'session: loop {
            let mut closed_stream = session.receive_closed().await.ok();

            let recreate = loop {
                tokio::select! {
                    Some(activated) = activated_stream.next() => {
                        let slot_id = activated.shortcut_id().to_string();
                        if let Ok(config) = HotkeyConfig::load()
                            && let Some(slot) = config.find_slot(&slot_id)
                            && let Some(cmd) = parse_command(&slot.action)
                        {
                            cmd.execute().await;
                        }
                    }
                    Some(changed) = changed_stream.next() => {
                        on_triggers_updated(shortcuts_to_trigger_map(changed.shortcuts()));
                    }
                    Some(_) = async {
                        match closed_stream.as_mut() {
                            Some(stream) => stream.next().await,
                            None => std::future::pending().await,
                        }
                    } => {
                        eprintln!("Global hotkeys (portal): session was closed by desktop portal");
                        break 'session;
                    }
                    Some(cmd) = cmd_rx.recv() => {
                        match cmd {
                            PortalCommand::Sync => {
                                // The GlobalShortcuts portal specification only allows calling
                                // BindShortcuts once per session, so recreate the session on sync.
                                break Some((None, None));
                            }
                            PortalCommand::Configure { parent_window, reply } => {
                                let identifier = parse_window_identifier(parent_window.as_deref());
                                let has_unbound = has_unbound_slots(&portal, &session).await;
                                if portal.version() >= 2 && !has_unbound {
                                    let result = portal
                                        .configure_shortcuts(
                                            &session,
                                            identifier.as_ref(),
                                            ConfigureShortcutsOptions::default(),
                                        )
                                        .await
                                        .map_err(|e| format!("ConfigureShortcuts failed: {e}"));
                                    let _ = reply.send(result);
                                } else {
                                    // Either there are local slots not yet registered in the portal,
                                    // or the portal is v1 (no ConfigureShortcuts): recreate the
                                    // session and run BindShortcuts to register & show the dialog.
                                    break Some((identifier, Some(reply)));
                                }
                            }
                        }
                    }
                    else => {
                        eprintln!("Global hotkeys (portal): event stream ended");
                        break 'session;
                    }
                }
            };

            drop(closed_stream);

            if let Some((identifier, reply)) = recreate {
                let _ = session.close().await;
                match portal.create_session(CreateSessionOptions::default()).await {
                    Ok(new_session) => {
                        session = new_session;
                    }
                    Err(err) => {
                        let msg = format!("CreateSession failed: {err}");
                        eprintln!("Global hotkeys (portal): {msg}");
                        if let Some(reply) = reply {
                            let _ = reply.send(Err(msg));
                        }
                        break 'session;
                    }
                }

                let result = match HotkeyConfig::load() {
                    Ok(config) => {
                        if config.slots.is_empty() {
                            on_triggers_updated(HashMap::new());
                            Ok(())
                        } else {
                            match bind_config_shortcuts(
                                &portal,
                                &session,
                                &config,
                                identifier.as_ref(),
                            )
                            .await
                            {
                                Ok(bound) => {
                                    on_triggers_updated(shortcuts_to_trigger_map(&bound));
                                    Ok(())
                                }
                                Err(err) => Err(err),
                            }
                        }
                    }
                    Err(err) => Err(format!("Failed to load hotkeys: {err}")),
                };

                if let Some(reply) = reply {
                    let _ = reply.send(result);
                } else if let Err(err) = result {
                    eprintln!("Global hotkeys (portal): sync failed: {err}");
                }
            }
        }

        let _ = session.close().await;
    });

    Ok(PortalHandle { cmd_tx, task })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_chord_to_xdg_trigger() {
        assert_eq!(chord_to_xdg_trigger("Ctrl+A"), Some("CTRL+a".to_string()));
        assert_eq!(
            chord_to_xdg_trigger("Ctrl+Alt+Shift+Super+Z"),
            Some("CTRL+ALT+SHIFT+LOGO+z".to_string())
        );
        assert_eq!(chord_to_xdg_trigger("Alt+1"), Some("ALT+1".to_string()));
        assert_eq!(
            chord_to_xdg_trigger("Ctrl+Shift+F12"),
            Some("CTRL+SHIFT+F12".to_string())
        );

        assert_eq!(chord_to_xdg_trigger("A"), None);
        assert_eq!(chord_to_xdg_trigger(""), None);
        assert_eq!(chord_to_xdg_trigger("Ctrl+"), None);
        assert_eq!(chord_to_xdg_trigger("Meta+A"), None);
        assert_eq!(chord_to_xdg_trigger("Ctrl+Enter"), None);
    }
}

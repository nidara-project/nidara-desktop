// SPDX-License-Identifier: GPL-3.0-or-later
//! The GLib thread the registry lives on: it owns the `gio::Settings` (not `Send`) and the
//! file monitor, runs their change notifications, and answers the D-Bus side's calls. Every
//! change of a key's home, from any writer, comes out of `changes` as (key, value).

use super::followers::Snapshot;
use super::registry::{self, Store, Value};
use gio::prelude::*;
use std::cell::RefCell;
use std::sync::{Arc, Mutex};
use tokio::sync::{Notify, oneshot};

/// Changes heard on the GLib thread, waiting to be announced. Pushed BEFORE that thread
/// answers the call that caused them, so `Apply` finds its own change here.
pub struct Changes {
    pub(super) prompts: super::consent::Prompts,
    pending: Mutex<Vec<(String, Value)>>,
    pub notify: Notify,
    pub followers: tokio::sync::watch::Sender<Snapshot>,
}
impl Default for Changes {
    fn default() -> Self {
        Self {
            pending: Mutex::new(Vec::new()),
            prompts: Default::default(),
            notify: Notify::new(),
            followers: tokio::sync::watch::channel(Snapshot::default()).0,
        }
    }
}
impl Changes {
    pub fn publish(&self) {
        STORE.with(|s| {
            if let Some(st) = s.borrow().as_ref() {
                let snapshot = Snapshot::read(st);
                self.followers.send_if_modified(|old| {
                    if *old == snapshot {
                        return false;
                    }
                    *old = snapshot;
                    true
                });
            }
        });
    }
    pub(super) fn push(&self, name: &str, value: Value) {
        if registry::find(name).is_some_and(registry::settings_only) {
            self.prompts.changed(name);
        }
        self.pending.lock().unwrap().push((name.to_owned(), value));
        self.notify.notify_one();
    }
    pub fn take(&self) -> Vec<(String, Value)> {
        std::mem::take(&mut self.pending.lock().unwrap())
    }
}

thread_local! {
    static STORE: RefCell<Option<Store>> = const { RefCell::new(None) };
    /// Held for the life of the thread: a monitor nobody references is collected and says
    /// nothing.
    static MONITORS: RefCell<Vec<gio::FileMonitor>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone)]
pub struct Handle {
    ctx: glib::MainContext,
}
impl Handle {
    /// `f` on the GLib thread, with the store; its answer.
    pub async fn call<R: Send + 'static>(&self, f: impl FnOnce(&Store) -> R + Send + 'static) -> R {
        let (tx, rx) = oneshot::channel();
        self.ctx.invoke(move || {
            STORE.with(|s| {
                let s = s.borrow();
                let _ = tx.send(f(s
                    .as_ref()
                    .expect("the store is set before the loop runs")));
            })
        });
        rx.await
            .expect("the GLib thread lives as long as the daemon")
    }
}

fn announce(changes: &Changes, name: &'static str) {
    STORE.with(|s| {
        if let Some(st) = s.borrow().as_ref()
            && let Some(key) = registry::find(name)
            && registry::available(st, key)
        {
            changes.push(name, registry::get(st, key));
        }
    });
    changes.publish();
}

/// The user manager drops `NIDARA_LOGIN_LANGUAGE`, so services it starts again never see it.
fn forget_login_language() {
    let unset = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).and_then(|bus| {
        bus.call_sync(
            Some("org.freedesktop.systemd1"),
            "/org/freedesktop/systemd1",
            "org.freedesktop.systemd1.Manager",
            "UnsetEnvironment",
            Some(&(vec!["NIDARA_LOGIN_LANGUAGE"],).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            2000,
            gio::Cancellable::NONE,
        )
    });
    if let Err(e) = unset {
        eprintln!("[config] NIDARA_LOGIN_LANGUAGE stays in the user manager: {e}");
    }
}

pub fn spawn(changes: Arc<Changes>) -> Handle {
    let ctx = glib::MainContext::new();
    let thread_ctx = ctx.clone();
    std::thread::Builder::new()
        .name("config-glib".into())
        .spawn(move || {
            let ctx = thread_ctx;
            ctx.with_thread_default(|| {
                let store = Store::new();
                // #1195 L4: the language chosen on the login screen becomes this person's,
                // the same setting Settings writes (#1197). The manager checked it is one the
                // system has; a language whose input engine is missing is refused here as it
                // is in Settings, and the session runs in it this once.
                if let Some(lang) = std::env::var("NIDARA_LOGIN_LANGUAGE")
                    .ok()
                    .filter(|l| !l.is_empty())
                {
                    if let Err(e) = registry::set(
                        &store,
                        registry::LANGUAGE_KEY,
                        &lang,
                        registry::Door::Ordinary,
                    ) {
                        eprintln!("[config] the login screen's language was not kept: {e:?}");
                    }
                    // Once: a restart of this daemon must not undo what Settings changed since.
                    forget_login_language();
                }
                for key in registry::keys() {
                    for (schema, k) in key.watch {
                        if let Some(settings) =
                            store.settings(schema).filter(|_| store.has(schema, k))
                        {
                            let changes = changes.clone();
                            let name = key.name;
                            settings.connect_changed(Some(k), move |_, _| announce(&changes, name));
                        }
                    }
                }
                // power-profiles-daemon: its own signals, never a poll.
                {
                    let changes = changes.clone();
                    registry::watch_profile(move || {
                        STORE.with(|s| {
                            if let Some(st) = s.borrow().as_ref() {
                                registry::refresh_profile(st);
                            }
                        });
                        announce(&changes, registry::PROFILE_KEY);
                    });
                }
                // The time zone: timedated's signal, and our own write once it is set.
                {
                    let changes = changes.clone();
                    registry::watch_timezone(move || announce(&changes, registry::TIMEZONE_KEY));
                }
                // Both user locale settings share this file.
                match gio::File::for_path(registry::locale_file(&store))
                    .monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
                {
                    Ok(monitor) => {
                        let changes = changes.clone();
                        monitor.connect_changed(move |_, _, _, _| {
                            announce(&changes, registry::FORMAT_KEY);
                            announce(&changes, registry::LANGUAGE_KEY);
                        });
                        MONITORS.with(|m| m.borrow_mut().push(monitor));
                    }
                    Err(e) => eprintln!("[config] cannot watch the user locale file: {e}"),
                }
                // GNOME's wallpaper keys: an app that sets the wallpaper by writing them
                // (#1044). The file changes, and its monitor below announces it.
                for k in ["picture-uri", "picture-uri-dark"] {
                    if let Some(background) = store
                        .settings(registry::BACKGROUND)
                        .filter(|_| store.has(registry::BACKGROUND, k))
                    {
                        background.connect_changed(Some(k), move |background, k| {
                            let uri = background.string(k);
                            if uri.is_empty() {
                                return;
                            }
                            STORE.with(|s| {
                                if let Some(st) = s.borrow().as_ref()
                                    && let Err(e) = registry::adopt_gnome_wallpaper(st, &uri)
                                {
                                    eprintln!("[config] {k} is not a wallpaper here: {e}");
                                }
                            });
                        });
                    }
                }
                // The wallpaper's file: whoever writes it (the TypeScript shell, a script).
                let file = gio::File::for_path(store.wallpaper_file());
                match file.monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE) {
                    Ok(monitor) => {
                        let changes = changes.clone();
                        monitor.connect_changed(move |_, _, _, _| {
                            for key in registry::keys().iter().filter(|k| k.file) {
                                announce(&changes, key.name);
                            }
                        });
                        MONITORS.with(|m| m.borrow_mut().push(monitor));
                    }
                    Err(e) => eprintln!("[config] cannot watch the wallpaper file: {e}"),
                }
                let idle_serial = store.idle_serial.clone();
                STORE.with(|s| *s.borrow_mut() = Some(store));
                changes.publish();
                let updates = changes.clone();
                let context = ctx.clone();
                std::thread::Builder::new()
                    .name("config-hyalo".into())
                    .spawn(move || {
                        loop {
                            let serial = idle_serial.load(std::sync::atomic::Ordering::SeqCst);
                            let compositor = registry::read_compositor();
                            let idle = registry::read_idle();
                            let updates = updates.clone();
                            context.invoke(move || {
                                STORE.with(|s| {
                                    if let Some(st) = s.borrow().as_ref() {
                                        if st.idle_serial.load(std::sync::atomic::Ordering::SeqCst)
                                            != serial
                                        {
                                            return;
                                        }
                                        let before = st.idle.replace(idle);
                                        let previous_input =
                                            st.input.replace(compositor["input"].clone());
                                        let previous_workspaces =
                                            st.workspaces.replace(compositor["workspaces"].clone());
                                        for key in registry::keys() {
                                            let changed = registry::idle_field(key.name)
                                                .is_some_and(|step| {
                                                    step.of(&before) != step.of(&st.idle.borrow())
                                                })
                                                || registry::input_changed(
                                                    key.name,
                                                    &previous_input,
                                                    &st.input.borrow(),
                                                )
                                                || registry::workspaces_changed(
                                                    key.name,
                                                    &previous_workspaces,
                                                    &st.workspaces.borrow(),
                                                );
                                            if changed && registry::available(st, key) {
                                                updates.push(key.name, registry::get(st, key));
                                            }
                                        }
                                    }
                                })
                            });
                            std::thread::sleep(std::time::Duration::from_secs(2));
                        }
                    })
                    .expect("Hyalo settings watcher");
                glib::MainLoop::new(Some(&ctx), false).run();
            })
            .expect("a fresh context is free to own");
        })
        .expect("spawning the GLib thread");
    Handle { ctx }
}

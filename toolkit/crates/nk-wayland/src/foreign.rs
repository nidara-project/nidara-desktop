// SPDX-License-Identifier: LGPL-3.0-or-later
//! xdg-foreign-v2 parentage for portal dialogs and nonmodal auxiliary windows.
use crate::{Result, Surface};
use std::sync::{Arc, Weak, mpsc};
use wayland_client::{Dispatch, Proxy, delegate_noop};
use wayland_protocols::xdg::foreign::zv2::client::{
    zxdg_exported_v2, zxdg_exporter_v2, zxdg_imported_v2, zxdg_importer_v2,
};

/// A single launch on another connection. Only the exporting surface owns the lifetime.
pub struct AuxiliaryParent {
    pub(crate) handle: mpsc::Receiver<String>,
    pub(crate) owner: Weak<()>,
    pub(crate) app_id: &'static str,
}

impl AuxiliaryParent {
    pub fn app_id(&self) -> &'static str {
        self.app_id
    }
}

/// Only Unsupported permits a caller to use an empty portal parent_window.
#[derive(Debug, PartialEq, Eq)]
pub enum ForeignParent<'a> {
    Unsupported,
    Pending,
    Ready(&'a str),
}
#[derive(Default)]
enum Handle {
    #[default]
    Pending,
    Ready(String),
    Failed,
}
impl Handle {
    fn accept(&mut self, handle: String) {
        if matches!(self, Self::Pending) {
            *self = if handle.is_empty() {
                Self::Failed
            } else {
                Self::Ready(format!("wayland:{handle}"))
            };
        }
    }
    fn parent(&self) -> Result<ForeignParent<'_>> {
        match self {
            Self::Pending => Ok(ForeignParent::Pending),
            Self::Ready(handle) => Ok(ForeignParent::Ready(handle)),
            Self::Failed => Err("xdg-foreign returned an empty parent handle".into()),
        }
    }
}
#[derive(Default)]
pub(crate) struct Foreign {
    pub(crate) exporter: Option<zxdg_exporter_v2::ZxdgExporterV2>,
    pub(crate) imported: Option<zxdg_imported_v2::ZxdgImportedV2>,
    pub(crate) import_revoked: bool,
    exported: Option<zxdg_exported_v2::ZxdgExportedV2>,
    handle: Handle,
    lifetime: Arc<()>,
    waiting: Vec<mpsc::Sender<String>>,
    pub(crate) owner: Option<Weak<()>>,
}
impl Foreign {
    fn exported_handle(&mut self, handle: String) {
        self.handle.accept(handle);
        for tx in self.waiting.drain(..) {
            if let Handle::Ready(id) = &self.handle {
                let _ = tx.send(id.clone());
            }
        }
    }

    pub(crate) fn destroy(&mut self) {
        if let Some(imported) = self.imported.take() {
            imported.destroy();
        }
        if let Some(exported) = self.exported.take() {
            exported.destroy();
        }
        if let Some(exporter) = self.exporter.take() {
            exporter.destroy();
        }
        self.waiting.clear();
        self.lifetime = Arc::default();
        self.handle = Handle::Pending;
        self.import_revoked = false;
    }
}
impl Surface {
    /// Start exporting without waiting on the UI thread. The auxiliary loop receives
    /// the identifier when the compositor answers, even for concurrent opens.
    pub fn auxiliary_parent(&mut self) -> Result<AuxiliaryParent> {
        if self.is_closed() || !self.configured {
            return Err("auxiliary window needs a live configured parent".into());
        }
        let (tx, handle) = mpsc::channel();
        match self.portal_parent()? {
            ForeignParent::Unsupported => {
                return Err("auxiliary window requires xdg-foreign-v2".into());
            }
            ForeignParent::Pending => self.foreign.waiting.push(tx),
            ForeignParent::Ready(id) => {
                let _ = tx.send(id.to_owned());
            }
        }
        Ok(AuxiliaryParent {
            handle,
            owner: Arc::downgrade(&self.foreign.lifetime),
            app_id: self.app_id,
        })
    }

    /// Poll the portal parent identifier; never roundtrips or blocks the UI.
    pub fn portal_parent(&mut self) -> Result<ForeignParent<'_>> {
        if self.toplevel.is_none() {
            return Err("portal parent requires an xdg toplevel".into());
        }
        let Some(exporter) = &self.foreign.exporter else {
            return Ok(ForeignParent::Unsupported);
        };
        if !self.configured {
            return Ok(ForeignParent::Pending);
        }
        if self.foreign.exported.is_none() {
            let surface = self
                .surface
                .as_ref()
                .ok_or("portal parent surface was destroyed")?;
            self.foreign.exported = Some(exporter.export_toplevel(surface, &self.qh, ()));
        }
        self.foreign.handle.parent()
    }
}
impl Dispatch<zxdg_exported_v2::ZxdgExportedV2, ()> for Surface {
    fn event(
        state: &mut Self,
        proxy: &zxdg_exported_v2::ZxdgExportedV2,
        event: zxdg_exported_v2::Event,
        _: &(),
        _: &wayland_client::Connection,
        _: &wayland_client::QueueHandle<Self>,
    ) {
        if state
            .foreign
            .exported
            .as_ref()
            .is_none_or(|current| current.id() != proxy.id())
        {
            return;
        }
        if let zxdg_exported_v2::Event::Handle { handle } = event {
            state.foreign.exported_handle(handle);
        }
    }
}
delegate_noop!(Surface: ignore zxdg_exporter_v2::ZxdgExporterV2);
delegate_noop!(Surface: ignore zxdg_importer_v2::ZxdgImporterV2);
impl Dispatch<zxdg_imported_v2::ZxdgImportedV2, ()> for Surface {
    fn event(
        state: &mut Self,
        proxy: &zxdg_imported_v2::ZxdgImportedV2,
        event: zxdg_imported_v2::Event,
        _: &(),
        _: &wayland_client::Connection,
        _: &wayland_client::QueueHandle<Self>,
    ) {
        if matches!(event, zxdg_imported_v2::Event::Destroyed)
            && state.foreign.imported.as_ref() == Some(proxy)
        {
            state.foreign.import_revoked = true;
            if state.commits > 0 {
                state.close();
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_export_serves_concurrent_children_and_destruction_revokes_the_owner() {
        let mut foreign = Foreign::default();
        let owner = Arc::downgrade(&foreign.lifetime);
        let (one, first) = mpsc::channel();
        let (two, second) = mpsc::channel();
        foreign.waiting.extend([one, two]);
        foreign.exported_handle("handle".into());
        assert_eq!(first.try_recv().unwrap(), "wayland:handle");
        assert_eq!(second.try_recv().unwrap(), "wayland:handle");
        assert!(owner.upgrade().is_some());
        foreign.destroy();
        assert!(owner.upgrade().is_none());
    }

    #[test]
    fn failed_export_or_owner_loss_releases_pending_children() {
        for failed in [false, true] {
            let mut foreign = Foreign::default();
            let (tx, rx) = mpsc::channel();
            foreign.waiting.push(tx);
            if failed {
                foreign.exported_handle(String::new());
            } else {
                foreign.destroy();
            }
            assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Disconnected));
        }
    }

    #[test]
    fn pending_is_not_unparented_and_received_handle_is_opaque_and_retained() {
        let mut handle = Handle::default();
        assert_eq!(handle.parent().unwrap(), ForeignParent::Pending);
        handle.accept("opaque/a:b".into());
        assert_eq!(
            handle.parent().unwrap(),
            ForeignParent::Ready("wayland:opaque/a:b")
        );
        handle.accept("later".into());
        assert_eq!(
            handle.parent().unwrap(),
            ForeignParent::Ready("wayland:opaque/a:b")
        );
    }
    #[test]
    fn invalid_handle_stays_an_error_instead_of_empty_parent_fallback() {
        let mut handle = Handle::default();
        handle.accept(String::new());
        assert!(handle.parent().is_err());
        handle.accept("later".into());
        assert!(handle.parent().is_err());
    }
}

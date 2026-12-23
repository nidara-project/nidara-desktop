// SPDX-License-Identifier: LGPL-3.0-or-later
//! The exported components and colours of one appearance, for the styles of pieces made by
//! other crates: each reads its own entry, once.
use serde_json::Value;
use std::{
    any::{Any, TypeId},
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

/// A style read from a [Sheet].
pub trait SheetStyle: Any + Send + Sync + Sized {
    fn read(sheet: &Sheet) -> Result<Self, String>;
}

struct Held {
    components: Value,
    colors: Value,
    styles: Mutex<HashMap<TypeId, Arc<dyn Any + Send + Sync>>>,
}
#[derive(Clone)]
pub struct Sheet(Arc<Held>);
impl Sheet {
    /// `components` is `components.json`'s; `colors` holds the colour set under `tokens`.
    pub fn new(components: Value, colors: Value) -> Self {
        Self(Arc::new(Held {
            components,
            colors,
            styles: Mutex::default(),
        }))
    }
    pub fn components(&self) -> &Value {
        &self.0.components
    }
    pub fn colors(&self) -> &Value {
        &self.0.colors
    }
    /// A style, read the first time it is asked for. An export without it is a broken install,
    /// which the crate that owns the style proves against the real one in its tests.
    pub fn style<T: SheetStyle>(&self) -> Arc<T> {
        self.check::<T>().unwrap_or_else(|e| panic!("{e}"))
    }
    pub fn check<T: SheetStyle>(&self) -> Result<Arc<T>, String> {
        let id = TypeId::of::<T>();
        let held = |any: &Arc<dyn Any + Send + Sync>| {
            any.clone()
                .downcast::<T>()
                .expect("a style is kept under its own type")
        };
        let styles = || self.0.styles.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(kept) = styles().get(&id) {
            return Ok(held(kept));
        }
        let read: Arc<T> = Arc::new(T::read(self)?);
        styles().insert(id, read.clone());
        Ok(read)
    }
}
impl PartialEq for Sheet {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            || (self.0.components == other.0.components && self.0.colors == other.0.colors)
    }
}
impl std::fmt::Debug for Sheet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Sheet")
    }
}

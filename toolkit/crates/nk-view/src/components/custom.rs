// SPDX-License-Identifier: LGPL-3.0-or-later
//! Pieces made outside the toolkit: a component and a reported value the toolkit draws, lays
//! out and routes without knowing what they are (VIEW.md, "The toolkit and the library").
use super::{Component, Part, Value};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _, ser::Error as _};
use std::{any::Any, fmt::Debug};

/// What a type needs to travel in a view without the toolkit naming it. Every type that can be
/// cloned, compared, described and written has it.
pub trait Foreign: Any + Debug {
    fn boxed(&self) -> Box<dyn Foreign>;
    fn same(&self, other: &dyn Any) -> bool;
    fn written(&self) -> serde_json::Result<serde_json::Value>;
}
impl<T: Any + Clone + PartialEq + Debug + Serialize> Foreign for T {
    fn boxed(&self) -> Box<dyn Foreign> {
        Box::new(self.clone())
    }
    fn same(&self, other: &dyn Any) -> bool {
        other.downcast_ref::<T>() == Some(self)
    }
    fn written(&self) -> serde_json::Result<serde_json::Value> {
        serde_json::to_value(self)
    }
}

/// A component of another crate, in a view.
pub struct CustomPart {
    held: Box<dyn Foreign>,
    /// The one conversion that needs the concrete type.
    component: fn(&dyn Any) -> &dyn Component,
}
fn component_of<T: Component>(held: &dyn Any) -> &dyn Component {
    held.downcast_ref::<T>()
        .expect("a custom part keeps the type it was made with")
}
impl CustomPart {
    pub(super) fn component(&self) -> &dyn Component {
        (self.component)(&*self.held)
    }
}
impl Clone for CustomPart {
    fn clone(&self) -> Self {
        Self {
            held: (*self.held).boxed(),
            component: self.component,
        }
    }
}
impl PartialEq for CustomPart {
    fn eq(&self, other: &Self) -> bool {
        self.held.same(&*other.held)
    }
}
/// By the component's own name: what a warning about it says.
impl Debug for CustomPart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.held.fmt(f)
    }
}
impl Serialize for CustomPart {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let written = self.held.written().map_err(S::Error::custom)?;
        #[cfg(any(test, feature = "testing"))]
        WRITTEN.with_borrow_mut(|w| w.push((written.clone(), self.clone())));
        written.serialize(s)
    }
}
#[cfg(any(test, feature = "testing"))]
thread_local! {
    /// The parts this thread's test wrote, to read its view back with.
    static WRITTEN: std::cell::RefCell<Vec<(serde_json::Value, CustomPart)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}
/// A written view keeps what a custom part says, never the part: only its own crate can make it.
impl<'de> Deserialize<'de> for CustomPart {
    #[cfg(any(test, feature = "testing"))]
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let said = serde_json::Value::deserialize(d)?;
        WRITTEN
            .with_borrow(|w| w.iter().find(|(v, _)| *v == said).map(|(_, p)| p.clone()))
            .ok_or_else(|| D::Error::custom("this test wrote no such part"))
    }
    #[cfg(not(any(test, feature = "testing")))]
    fn deserialize<D: Deserializer<'de>>(_: D) -> Result<Self, D::Error> {
        Err(D::Error::custom("a custom part is made by its own crate"))
    }
}
impl Part {
    pub fn custom<T: Component + Clone + PartialEq + Debug + Serialize>(component: T) -> Self {
        Self::Custom(CustomPart {
            held: Box::new(component),
            component: component_of::<T>,
        })
    }
    /// The custom component this holds, when it is a `T`.
    pub fn as_custom<T: Component>(&self) -> Option<&T> {
        match self {
            Self::Custom(c) => (&*c.held as &dyn Any).downcast_ref(),
            _ => None,
        }
    }
    pub fn as_custom_mut<T: Component>(&mut self) -> Option<&mut T> {
        match self {
            Self::Custom(c) => (&mut *c.held as &mut dyn Any).downcast_mut(),
            _ => None,
        }
    }
}

/// A value another crate's component reports.
pub struct CustomValue(Box<dyn Foreign>);
impl Clone for CustomValue {
    fn clone(&self) -> Self {
        Self((*self.0).boxed())
    }
}
impl PartialEq for CustomValue {
    fn eq(&self, other: &Self) -> bool {
        self.0.same(&*other.0)
    }
}
impl Debug for CustomValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
impl Serialize for CustomValue {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.written().map_err(S::Error::custom)?.serialize(s)
    }
}
impl<'de> Deserialize<'de> for CustomValue {
    fn deserialize<D: Deserializer<'de>>(_: D) -> Result<Self, D::Error> {
        Err(D::Error::custom("a custom value is made by its own crate"))
    }
}
impl Value {
    pub fn custom<T: Any + Clone + PartialEq + Debug + Serialize>(value: T) -> Self {
        Self::Custom(CustomValue(Box::new(value)))
    }
    /// The custom value this holds, when it is a `T`.
    pub fn as_custom<T: Any>(&self) -> Option<&T> {
        match self {
            Self::Custom(v) => (&*v.0 as &dyn Any).downcast_ref(),
            _ => None,
        }
    }
}

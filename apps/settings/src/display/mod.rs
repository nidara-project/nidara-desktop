// SPDX-License-Identifier: GPL-3.0-or-later
//! Native Display1 consumers. Geometry/brightness are service state, never Config1.
pub mod client;
pub mod model;
pub mod selector;
pub mod view;

#[cfg(test)]
mod tests;

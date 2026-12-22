// SPDX-License-Identifier: LGPL-3.0-or-later
//! Nidara's toolkit, as an app sees it: `nk::Button`, `nk::Row`, `nk::Window` (#1079).
//!
//! Every piece is a type named for what it is, GTK's name wherever GTK has the same piece, and
//! built one way: `new` with what it cannot do without, chained setters for the rest, and into
//! the tree with `.into()`. Start every file that builds an interface with
//! `use nk::prelude::*;`.
//!
//! ```
//! nk::actions! {
//!     enum Do { Save = "save" }
//! }
//! let page: nk::Node = nk::column![
//!     nk::text("Profile").style(nk::Type::Title2),
//!     nk::Button::new("save", "Save", Do::Save),
//! ]
//! .gap(nk::Space::S3)
//! .into();
//! ```
//!
//! Two layers live behind this one name (VIEW.md, "The toolkit and the library"): the toolkit
//! (`nk-view`: how each piece works, as GTK) and Nidara's library over it (`nk-library`: its own
//! pieces and assemblies, as libadwaita). The library uses the toolkit; the toolkit cannot name
//! the library, since it does not depend on it. An app chooses pieces from both and assembles
//! none by hand: what makes pieces (`nk_view::making`) is not here.
pub use nk_files as files;
pub use nk_library::*;
pub use nk_text::TextStyle;
pub use nk_view::*;

/// Ready-made assemblies, the library's, and the toolkit's dialogs.
pub mod assemblies {
    pub use nk_library::assemblies::*;
    pub use nk_view::dialogs::*;
}
/// Every piece's setters: `use nk::prelude::*;`.
pub mod prelude {
    pub use nk_library::{LibraryTokens, SidebarWindow};
    pub use nk_view::prelude::*;
}
/// The door for the crates that make pieces is closed to apps:
/// ```compile_fail
/// use nk::making::Make;
/// ```
#[allow(hidden_glob_reexports)]
mod making {}

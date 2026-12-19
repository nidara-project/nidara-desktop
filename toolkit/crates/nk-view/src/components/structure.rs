// SPDX-License-Identifier: LGPL-3.0-or-later
//! Two structural pieces whose measures are the tokens' (`toolkit/tokens/structure.json`), so
//! they are components, which read them as they build: the action bar (`nk::ActionBar`,
//! `Gtk.ActionBar`), a row of commands along a view's edge, and the flow box (`nk::FlowBox`,
//! `Gtk.FlowBox`), children that go on to a new line when a row is full. Both only place the
//! app's nodes: what they hold keeps its own input, focus and reader nodes.
use super::*;
use crate::view::RegionRole;

/// A row of commands along the edge of a view (VIEW.md §37).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActionBar {
    /// What a reader calls the tool bar.
    pub name: String,
    pub start: Vec<Node>,
    pub center: Vec<Node>,
    pub end: Vec<Node>,
    /// It lies along the top of what it serves, so its line is under it; else along the
    /// bottom, its line above it (GTK's and AppKit's place for it).
    pub top: bool,
}
impl Component for ActionBar {
    fn contains_controls(&self) -> bool {
        self.start
            .iter()
            .chain(&self.center)
            .chain(&self.end)
            .any(Node::holds_control)
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = &cx.look.tokens.structure;
        // Start at the start, end at the end, and the middle in the middle of the bar, not of
        // the room the other two leave: let layout balance the two spacers.
        let mut items = self.start.clone();
        items.push(Node::spacer(cx.key("before")));
        items.extend(self.center.iter().cloned());
        if !self.center.is_empty() {
            items.push(Node::spacer(cx.key("after")));
        }
        items.extend(self.end.iter().cloned());
        let mut commands = Node::row(cx.key("commands"), items)
            .gap(t.bar_gap)
            .padding(crate::Padding::symmetric(t.bar_padding.0, t.bar_padding.1))
            .align(crate::Align::Center);
        if !self.center.is_empty()
            && let crate::view::Kind::Stack(row) = &mut commands.kind
        {
            let first = self.start.len();
            row.center_gaps = Some([first, first + self.center.len() + 1]);
        }
        let line = Node::rule(cx.key("line")).height(1.);
        let parts = if self.top {
            vec![commands, line]
        } else {
            vec![line, commands]
        };
        Node::column(cx.key("bar"), parts).region(RegionRole::ToolBar, self.name.clone())
    }
}

/// Children one beside the other that go on to a new line when the row is full (VIEW.md §37).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlowBox {
    pub children: Vec<Node>,
    /// What a reader calls the group; none: it is only layout.
    pub name: Option<String>,
    pub gap: Option<crate::tokens::Space>,
    pub line_gap: Option<crate::tokens::Space>,
}
impl Component for FlowBox {
    fn contains_controls(&self) -> bool {
        self.children.iter().any(Node::holds_control)
    }
    fn body(&self, cx: &Build<'_>) -> Node {
        let t = &cx.look.tokens.structure;
        let row = Node::row(cx.key("flow"), self.children.clone())
            .gap(self.gap.unwrap_or(t.flow_gap))
            .wrap(self.line_gap.unwrap_or(t.flow_line_gap))
            .align(crate::Align::Start);
        match &self.name {
            Some(name) => row.region(RegionRole::Grouping, name.clone()),
            None => row,
        }
    }
}

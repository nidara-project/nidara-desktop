// SPDX-License-Identifier: GPL-3.0-or-later
//! Display1 page for Window. A visit owns its own lease connection. The same model draws
//! Settings' page (`rows`) and the Super+P selector's (`selector_rows`): the monitors, and
//! the projections as one list, where a choice is previewed at once.
use super::{
    client::{Client, Command, State},
    model::*,
};
use crate::exports::Exports;
use nk::{
    Activated, Arrangement, ArrangementItem, ArrangementProjection, Node, Space, Type, Value,
    Weight, Window,
};

pub(crate) const ID: &str = "display";
const PREFIX: &str = "display:";
const TRANSFORMS: [&str; 8] = [
    "normal",
    "90",
    "180",
    "270",
    "flipped",
    "flipped-90",
    "flipped-180",
    "flipped-270",
];
const VRR: [&str; 3] = ["off", "on", "games"];
const PRESETS: [(&str, Preset, &str); 4] = [
    ("internal", Preset::Internal, "Internal only"),
    ("external", Preset::External, "External only"),
    ("extend", Preset::Extend, "Extend"),
    ("mirror", Preset::Mirror, "Duplicate"),
];

#[derive(Default)]
pub struct Display {
    client: Option<Client>,
    state: State,
    selected: String,
    draft: Option<Layout>,
    busy: bool,
    drag: Option<Drag>,
    coordinates: [Option<String>; 2],
}

struct Drag {
    id: String,
    origin: (i32, i32),
    projection: ArrangementProjection,
}

fn label<'a>(e: &'a Exports, key: &str) -> Result<&'a str, String> {
    e.text(&format!("settings.display.{key}"))
}

fn label_or<'a>(e: &'a Exports, key: &str, fallback: &'a str) -> &'a str {
    e.optional_text(&format!("settings.display.{key}"), fallback)
}

fn display_error(e: &Exports) -> &str {
    label_or(
        e,
        "native.error",
        "Could not read or apply display settings. See the journal for details.",
    )
}

fn display_busy(e: &Exports) -> &str {
    label_or(e, "native.busy", "Display change in progress…")
}

fn diagram_items(
    snapshot: &Snapshot,
    layout: &Layout,
    selected: &str,
    movable: bool,
) -> Vec<ArrangementItem> {
    layout
        .outputs
        .iter()
        .filter(|setting| setting.enabled)
        .filter_map(|setting| {
            let output = snapshot
                .outputs
                .iter()
                .find(|output| output.id == setting.id)?;
            let (width, height) = dimensions(setting, output)?;
            let name = format!("{} · {}", output.number, output.connector);
            Some(ArrangementItem {
                key: format!("display/diagram/{}", output.id).into(),
                action: format!("display:diagram:{}", output.id),
                name: name.clone(),
                label: name,
                bounds: [
                    setting.x.into(),
                    setting.y.into(),
                    width.into(),
                    height.into(),
                ],
                selected: output.id == selected,
                movable,
            })
        })
        .collect()
}

fn scales(current: f64) -> Vec<f64> {
    let mut values: Vec<_> = (1..=16).map(|n| f64::from(n) / 4.).collect();
    if !values.contains(&current) {
        let index = values.partition_point(|value| *value < current);
        values.insert(index, current);
    }
    values
}

impl Display {
    pub fn visit(&mut self) {
        self.client = None;
        self.busy = false;
        match Client::connect() {
            Ok(client) => self.client = Some(client),
            Err(error) => self.state.error = Some(error),
        }
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        if let Some(client) = &self.client
            && let Some(state) = client.poll()
        {
            changed = true;
            self.busy = client.busy(&state);
            let old = self.state.snapshot.as_ref();
            let new = state.snapshot.as_ref();
            let replace_draft = self.state.owner != state.owner
                || match old.zip(new) {
                    Some((old, new)) => {
                        old.epoch != new.epoch
                            || old.layout != new.layout
                            || !old
                                .outputs
                                .iter()
                                .map(output_identity)
                                .eq(new.outputs.iter().map(output_identity))
                    }
                    None => true,
                }
                // A change refused shows what is on screen again: nothing waits to be applied.
                || (state.error.is_some()
                    && state.completed != self.state.completed
                    && state.owned.is_none());
            if replace_draft {
                self.draft = new.map(|snapshot| snapshot.layout.clone());
                self.coordinates = Default::default();
                self.drag = None;
            }
            if let Some(snapshot) = new
                && !snapshot
                    .outputs
                    .iter()
                    .any(|output| output.id == self.selected)
            {
                self.selected = snapshot
                    .outputs
                    .first()
                    .map_or_else(String::new, |output| output.id.clone());
                self.coordinates = Default::default();
            }
            self.state = state;
        }
        changed
    }

    fn send(&mut self, command: Command) {
        let Some(client) = &self.client else { return };
        let blocks = !matches!(command, Command::Brightness { .. });
        match client.send(command) {
            Ok(()) => self.busy |= blocks,
            Err(error) => self.state.error = Some(error),
        }
    }

    fn locked(&self, snapshot: &Snapshot) -> bool {
        self.busy || !snapshot.pending.token.is_empty() || !has(snapshot, "preview")
    }

    fn brightness(&self) -> Option<(&Brightness, &Device)> {
        let brightness = self.state.brightness.as_ref()?;
        let device = brightness.devices.iter().find(|device| {
            device.output_id == self.selected
                && device.available
                && device.writable
                && device.max > device.min
        })?;
        Some((brightness, device))
    }

    pub fn activate(
        &mut self,
        action: &Activated,
        held: bool,
        size: (f64, f64),
        inset: f64,
        activation: Option<String>,
    ) -> bool {
        let Some(action_name) = action.action.strip_prefix(PREFIX) else {
            return false;
        };
        if action_name == "refresh" && !self.busy {
            self.visit();
            return true;
        }
        if self.busy {
            return true;
        }
        if let ("brightness", Some(value), Some((brightness, device))) = (
            action_name,
            action.value.as_ref().and_then(Value::number),
            self.brightness(),
        ) {
            self.send(Command::Brightness {
                generation: brightness.generation,
                id: device.id.clone(),
                epoch: device.epoch,
                value: value.clamp(f64::from(device.min), f64::from(device.max)) as u32,
            });
            return true;
        }
        if self.state.owned.is_some() {
            return true;
        }
        let Some(snapshot) = self.state.snapshot.as_ref() else {
            return true;
        };
        if let ("output", Some(Value::Index(index))) = (action_name, &action.value) {
            if let Some(output) = snapshot.outputs.get(*index) {
                self.selected.clone_from(&output.id);
                self.coordinates = Default::default();
                self.drag = None;
            }
            return true;
        }
        // The selector's list: a projection chosen is previewed at once, and the session's
        // alert asks to keep it, as Apply's preview is.
        if let ("projection", Some(Value::Index(index))) = (action_name, &action.value) {
            if let Some((_, choice, _)) = PRESETS.get(*index)
                && !self.locked(snapshot)
                && let Ok(layout) = preset(snapshot, *choice)
                && layout != snapshot.layout
            {
                let command = Command::PreviewWithAlert {
                    owner: self.state.owner.clone(),
                    epoch: snapshot.epoch,
                    revision: snapshot.revision,
                    layout,
                    activation,
                };
                self.send(command);
            }
            return true;
        }
        let locked = self.locked(snapshot);
        let Some(layout) = self.draft.as_mut() else {
            return true;
        };
        if let Some(id) = action_name.strip_prefix("diagram:") {
            self.selected = id.to_owned();
            self.coordinates = Default::default();
            if let Some(Value::Displacement(dx, dy)) = action.value
                && !locked
                && layout.mirror_groups.is_empty()
            {
                if self.drag.as_ref().is_none_or(|drag| drag.id != id) {
                    let Some(setting) = layout
                        .outputs
                        .iter()
                        .find(|setting| setting.id == id && setting.enabled)
                    else {
                        return true;
                    };
                    self.drag = Some(Drag {
                        id: id.into(),
                        origin: (setting.x, setting.y),
                        projection: ArrangementProjection::fit(
                            &diagram_items(snapshot, layout, id, true),
                            size,
                            inset,
                        ),
                    });
                }
                if let Some(drag) = &self.drag
                    && let Some(setting) =
                        layout.outputs.iter_mut().find(|setting| setting.id == id)
                {
                    setting.x = (f64::from(drag.origin.0) + dx)
                        .round()
                        .clamp(-1_000_000., 1_000_000.) as i32;
                    setting.y = (f64::from(drag.origin.1) + dy)
                        .round()
                        .clamp(-1_000_000., 1_000_000.) as i32;
                }
                if !held && self.drag.take().is_some() && (dx != 0. || dy != 0.) {
                    snap(layout, &snapshot.outputs, id);
                    // Dropped: the arrangement is applied as it lands, like any other change.
                    if *layout != snapshot.layout {
                        let command = Command::PreviewWithAlert {
                            owner: self.state.owner.clone(),
                            epoch: snapshot.epoch,
                            revision: snapshot.revision,
                            layout: layout.clone(),
                            activation,
                        };
                        self.send(command);
                    }
                }
            }
            return true;
        }
        if locked {
            return true;
        }
        self.drag = None;
        match action_name {
            "identify" => {
                if has(snapshot, "identify") {
                    self.send(Command::Identify {
                        owner: self.state.owner.clone(),
                        epoch: snapshot.epoch,
                        revision: snapshot.revision,
                    });
                }
                return true;
            }
            // Enter in X or Y: what was typed there is applied below.
            "position" => {}
            action_name if action_name.starts_with("preset:") => {
                if let Some((_, choice, _)) = PRESETS
                    .iter()
                    .find(|(key, ..)| Some(*key) == action_name.strip_prefix("preset:"))
                    && let Ok(next) = preset(snapshot, *choice)
                {
                    *layout = next;
                    self.coordinates = Default::default();
                }
            }
            _ => {
                if let Err(error) = edit(
                    layout,
                    snapshot,
                    &self.selected,
                    action_name,
                    action.value.as_ref(),
                    &mut self.coordinates,
                ) {
                    self.state.error = Some(error);
                    return true;
                }
            }
        }
        // A change is applied as it is made, and the session's alert asks to keep it, as the
        // TS Settings did: there is no Apply. Only typing in X or Y waits, for Enter.
        if applies(action_name)
            && valid_coordinates(&self.coordinates)
            && *layout != snapshot.layout
        {
            let command = Command::PreviewWithAlert {
                owner: self.state.owner.clone(),
                epoch: snapshot.epoch,
                revision: snapshot.revision,
                layout: layout.clone(),
                activation,
            };
            self.send(command);
        }
        true
    }

    /// Whether `action` applies a change at once, so the window asks for an activation token
    /// before handing it over: the alert that asks to keep the change takes the focus with it.
    /// A drag applies when it is dropped, not while it moves.
    pub fn previews(action: &Activated, held: bool) -> bool {
        let Some(name) = action.action.strip_prefix(PREFIX) else {
            return false;
        };
        if name.starts_with("diagram:") {
            return !held
                && matches!(action.value, Some(Value::Displacement(dx, dy)) if dx != 0. || dy != 0.);
        }
        applies(name)
    }

    /// The projection the outputs are in now, as the selector's list counts them: what its
    /// keyboard focus starts on.
    pub fn current_projection(&self) -> Option<usize> {
        let current = current_preset(self.state.snapshot.as_ref()?);
        PRESETS.iter().position(|(_, choice, _)| *choice == current)
    }

    pub fn cancel_drag(&mut self) -> bool {
        let Some(drag) = self.drag.take() else {
            return false;
        };
        if let Some(layout) = self.draft.as_mut()
            && let Some(setting) = layout
                .outputs
                .iter_mut()
                .find(|setting| setting.id == drag.id)
        {
            (setting.x, setting.y) = drag.origin;
        }
        true
    }
}

/// The page's actions that change the layout and are applied at once: all of them but typing
/// in X or Y (applied on Enter, `position`), the drag (applied on drop) and Identify.
fn applies(action: &str) -> bool {
    matches!(
        action,
        "mode"
            | "scale"
            | "rotation"
            | "vrr"
            | "enabled"
            | "primary"
            | "before"
            | "after"
            | "position"
    ) || action.starts_with("preset:")
}

fn valid_coordinates(coordinates: &[Option<String>; 2]) -> bool {
    coordinates.iter().flatten().all(|text| {
        text.parse::<i32>()
            .is_ok_and(|number| (-1_000_000..=1_000_000).contains(&number))
    })
}

fn has(snapshot: &Snapshot, capability: &str) -> bool {
    snapshot
        .capabilities
        .iter()
        .any(|value| value == capability)
}

fn output_identity(output: &Output) -> (&str, &str, &str, bool, &[Mode]) {
    (
        &output.id,
        &output.identity,
        &output.connector,
        output.internal,
        &output.modes,
    )
}

fn edit(
    layout: &mut Layout,
    snapshot: &Snapshot,
    selected: &str,
    action: &str,
    value: Option<&Value>,
    coordinates: &mut [Option<String>; 2],
) -> Result<(), String> {
    if let ("enabled", Some(Value::Bool(enabled))) = (action, value) {
        set_enabled(layout, &snapshot.outputs, selected, *enabled)?;
        *coordinates = Default::default();
        return Ok(());
    }
    let Some(output) = snapshot.outputs.iter().find(|output| output.id == selected) else {
        return Ok(());
    };
    let follows = follower(layout, selected);
    let mirrors = mirrored(layout, selected);
    let Some(setting) = layout
        .outputs
        .iter_mut()
        .find(|setting| setting.id == selected && setting.enabled)
    else {
        return Ok(());
    };
    match (action, value) {
        ("primary", _) if !follows => layout.primary = selected.into(),
        ("before" | "after", _) if layout.mirror_groups.is_empty() => {
            reorder(
                layout,
                &snapshot.outputs,
                selected,
                if action == "before" { -1 } else { 1 },
            );
            *coordinates = Default::default();
        }
        ("mode", Some(Value::Index(index))) => {
            if let Some(mode) = output.modes.get(*index) {
                setting.mode.clone_from(&mode.id);
            }
        }
        ("scale", Some(Value::Index(index))) => {
            if let Some(scale) = scales(setting.scale).get(*index) {
                setting.scale = *scale;
            }
        }
        ("rotation", Some(Value::Index(index))) => {
            if let Some(value) = TRANSFORMS.get(*index) {
                setting.transform = (*value).into();
            }
        }
        ("vrr", Some(Value::Index(index))) if !mirrors && output.vrr_supported => {
            if let Some(value) = VRR.get(*index) {
                setting.vrr = (*value).into();
            }
        }
        ("x" | "y", Some(Value::Text(text))) if !follows => {
            let axis = usize::from(action == "y");
            coordinates[axis] = Some(text.clone());
            if let Ok(value) = text.parse::<i32>()
                && (-1_000_000..=1_000_000).contains(&value)
            {
                if axis == 0 {
                    setting.x = value;
                } else {
                    setting.y = value;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

pub(crate) fn diagram_metrics(host: &Window) -> ((f64, f64), f64) {
    let frame = &host.look().frame;
    let inset = host.look().tokens.spacing.px(Space::S3);
    ((frame.icon * 16., frame.icon * 8.), inset)
}

impl Display {
    pub fn rows(&self, host: &Window, e: &Exports) -> Result<Vec<Node>, String> {
        let types = &host.look().types;
        let body = || types.style(Type::Body, Weight::Regular);
        let title = |id, text| nk::Label::new(id, text, types.style(Type::Body, Weight::Medium));
        let button = |key: &str, text: &str, enabled: bool| {
            Ok::<_, String>(
                nk::Button::new(
                    format!("display/{key}"),
                    label(e, text)?,
                    format!("{PREFIX}{key}"),
                    body(),
                )
                .enabled(enabled)
                .into(),
            )
        };
        let row = |id: &str, text: &str, end: Node| {
            nk::ListRow::new(format!("display/row/{id}"), text, body())
                .trailing(end)
                .into()
        };
        let dropdown = |id: &str, text: &str, labels, chosen, enabled| {
            row(
                id,
                text,
                nk::DropDown::new(
                    format!("display/{id}"),
                    text,
                    format!("{PREFIX}{id}"),
                    labels,
                    chosen,
                )
                .enabled(enabled)
                .into(),
            )
        };
        let mut rows = Vec::new();
        if self.state.error.is_some() {
            rows.push(nk::Label::new("display/status", display_error(e), body()).into());
        }
        if self.state.owned.is_some() {
            rows.push(nk::Label::new("display/pending", display_busy(e), body()).into());
            return Ok(rows);
        }
        // A row of actions at the page's end, as wide as its button, not a bar across it.
        rows.push(
            nk::Row::new(
                "display/refresh/row",
                vec![button("refresh", "native.refresh", !self.busy)?],
            )
            .justify(nk::Justify::End)
            .into(),
        );
        let Some(snapshot) = self.state.snapshot.as_ref() else {
            if self.state.error.is_none() {
                rows.push(
                    nk::Label::new(
                        "display/loading",
                        e.text("settings.native.loading")?,
                        body(),
                    )
                    .into(),
                );
            }
            return Ok(rows);
        };
        if snapshot.outputs.is_empty() {
            rows.push(
                nk::Label::new(
                    "display/no-monitors",
                    label(e, "error.no-monitors")?,
                    body(),
                )
                .into(),
            );
            return Ok(rows);
        }
        let Some(layout) = self.draft.as_ref() else {
            return Ok(rows);
        };
        if !snapshot.pending.token.is_empty() {
            rows.push(nk::Label::new("display/busy", display_busy(e), body()).into());
        }
        let locked = self.locked(snapshot);
        let primary_text = label(e, "native.primary-label")?;
        let off_text = label(e, "vrr.off")?;
        let options = snapshot
            .outputs
            .iter()
            .map(|output| {
                let mut name = format!(
                    "{} · {} {} · {}",
                    output.number, output.make, output.model, output.connector
                );
                if layout.primary == output.id {
                    name.push_str(&format!(" · {primary_text}"));
                }
                if layout
                    .outputs
                    .iter()
                    .any(|setting| setting.id == output.id && !setting.enabled)
                {
                    name.push_str(&format!(" · {off_text}"));
                }
                nk::ListBoxOption::new(name)
            })
            .collect();
        rows.push(
            nk::ListBox::new(
                "display/output",
                label(e, "group.all")?,
                "display:output",
                options,
                body(),
            )
            .selected(
                snapshot
                    .outputs
                    .iter()
                    .position(|item| item.id == self.selected),
            )
            .into(),
        );

        // The diagram and the presets that rearrange it are one section: a heading over a
        // card, like every titled group of the page.
        let (size, inset) = diagram_metrics(host);
        let items = diagram_items(
            snapshot,
            layout,
            &self.selected,
            !locked && layout.mirror_groups.is_empty(),
        );
        let mut arrangement = Vec::new();
        if !items.is_empty() {
            let projection = self.drag.as_ref().map_or_else(
                || ArrangementProjection::fit(&items, size, inset),
                |drag| drag.projection,
            );
            arrangement.push(Arrangement::view(
                "display/diagram",
                size,
                projection,
                items,
                body(),
            ));
        }
        let presets = PRESETS
            .iter()
            .map(|(key, preset_kind, _)| {
                button(
                    &format!("preset:{key}"),
                    &format!("native.{key}"),
                    !locked && preset(snapshot, *preset_kind).is_ok(),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        arrangement.push(
            nk::Row::new("display/presets", presets)
                .gap(Space::S2)
                .into(),
        );
        rows.push(
            nk::Section::new(
                "display/arrangement/section",
                title("display/arrangement-title", label(e, "native.arrangement")?),
                nk::Group::new(
                    "display/arrangement",
                    nk::Column::new("display/arrangement/rows", arrangement)
                        .gap(Space::S3)
                        .align(nk::Align::Center)
                        .padding(nk::Padding::all(Space::S3)),
                ),
            )
            .footer(crate::section::note(
                "display/arrangement-hint",
                label(e, "native.arrangement-hint")?,
                types.style(Type::Small, Weight::Regular),
            ))
            .into(),
        );

        if let Some((output, setting)) = snapshot
            .outputs
            .iter()
            .find(|output| output.id == self.selected)
            .zip(
                layout
                    .outputs
                    .iter()
                    .find(|setting| setting.id == self.selected),
            )
        {
            let output_title = format!("{} · {}", output.number, output.connector);
            let enabled = label(e, "native.enabled")?;
            let edit = !locked && setting.enabled;
            let position = edit && !follower(layout, &output.id);
            let set_enabled = !locked
                && (!setting.enabled
                    || layout
                        .outputs
                        .iter()
                        .filter(|output| output.enabled)
                        .count()
                        > 1);
            let mut settings = vec![row(
                "enabled",
                enabled,
                nk::Switch::new(
                    "display/enabled",
                    enabled,
                    "display:enabled",
                    setting.enabled,
                )
                .enabled(set_enabled)
                .into(),
            )];
            settings.push(row(
                "primary",
                label(e, "native.primary-label")?,
                button(
                    "primary",
                    "native.primary",
                    position && layout.primary != output.id,
                )?,
            ));
            if !output.modes.is_empty() {
                let mode_labels = output
                    .modes
                    .iter()
                    .map(|mode| {
                        format!(
                            "{} × {} · {:.3} Hz",
                            mode.width,
                            mode.height,
                            f64::from(mode.refresh_mhz) / 1000.,
                        )
                    })
                    .collect();
                settings.push(dropdown(
                    "mode",
                    label(e, "resolution")?,
                    mode_labels,
                    output
                        .modes
                        .iter()
                        .position(|mode| mode.id == setting.mode)
                        .unwrap_or(0),
                    edit,
                ));
            }
            let scales = scales(setting.scale);
            settings.push(dropdown(
                "scale",
                label(e, "scale")?,
                scales.iter().map(|value| format!("{value}×")).collect(),
                scales
                    .iter()
                    .position(|value| *value == setting.scale)
                    .unwrap_or(0),
                edit,
            ));
            let normal = label(e, "rotation.normal")?;
            let flipped = label(e, "native.flipped")?;
            let rotations = TRANSFORMS
                .iter()
                .map(|value| match *value {
                    "normal" => normal.into(),
                    "flipped" => format!("{flipped} 0°"),
                    value if value.starts_with("flipped-") => format!("{flipped} {}°", &value[8..]),
                    value => format!("{value}°"),
                })
                .collect();
            settings.push(dropdown(
                "rotation",
                label(e, "rotation")?,
                rotations,
                TRANSFORMS
                    .iter()
                    .position(|value| *value == setting.transform)
                    .unwrap_or(0),
                edit,
            ));
            if output.vrr_supported {
                let values = ["vrr.off", "vrr.always", "vrr.games"]
                    .map(|key| label(e, key).map(str::to_owned));
                settings.push(dropdown(
                    "vrr",
                    label(e, "vrr")?,
                    values.into_iter().collect::<Result<Vec<_>, _>>()?,
                    VRR.iter()
                        .position(|value| *value == setting.vrr)
                        .unwrap_or(0),
                    edit && !mirrored(layout, &output.id),
                ));
            }
            for (axis, (id, coordinate)) in
                [("x", setting.x), ("y", setting.y)].into_iter().enumerate()
            {
                let name = label(e, &format!("native.{id}"))?;
                settings.push(row(
                    id,
                    name,
                    nk::Entry::new(
                        format!("display/{id}"),
                        name,
                        format!("{PREFIX}{id}"),
                        self.coordinates[axis]
                            .clone()
                            .unwrap_or_else(|| coordinate.to_string()),
                    )
                    .submit(format!("{PREFIX}position"))
                    .enabled(position)
                    .into(),
                ));
            }
            if let Some((_, device)) = self.brightness() {
                let text = label(e, "native.brightness")?;
                let range = nk::SliderRange::new(
                    device.min.into(),
                    device.max.into(),
                    1.,
                    device.current.into(),
                );
                settings.push(row(
                    "brightness",
                    text,
                    nk::SliderEnd::new(
                        "display/brightness",
                        text,
                        "display:brightness",
                        range,
                        body(),
                    )
                    .into(),
                ));
            }
            rows.push(
                crate::section::section(
                    "display/output-title",
                    &output_title,
                    "display/output-settings/group",
                    "display/output-settings/rows",
                    settings,
                    types,
                )
                .into(),
            );
            let reorder = edit && layout.mirror_groups.is_empty();
            rows.push(
                nk::Column::new(
                    "display/reorder",
                    vec![
                        button("before", "native.previous", reorder)?,
                        button("after", "native.next", reorder)?,
                    ],
                )
                .gap(Space::S1)
                .into(),
            );
        }
        rows.push(
            nk::Row::new(
                "display/actions",
                vec![button(
                    "identify",
                    "native.identify",
                    !locked && has(snapshot, "identify"),
                )?],
            )
            .gap(Space::S2)
            .into(),
        );
        Ok(rows)
    }

    /// The selector's page: its state, refresh, the monitors and the projections as one
    /// list, each previewed when chosen; one the outputs cannot take is dimmed.
    pub fn selector_rows(&self, host: &Window, e: &Exports) -> Vec<Node> {
        let types = &host.look().types;
        let body = || types.style(Type::Body, Weight::Regular);
        let note = |key: &str, text: &str| nk::Label::new(format!("display/{key}"), text, body());
        let mut rows = Vec::new();
        if self.state.error.is_some() {
            rows.push(note("status", display_error(e)).into());
        }
        if self.state.owned.is_some() {
            // The session's alert asks to keep it; here, only that one is waiting.
            rows.push(note("pending", display_busy(e)).into());
            return rows;
        }
        rows.push(
            nk::Button::new(
                "display/refresh",
                label_or(e, "native.refresh", "Refresh displays"),
                format!("{PREFIX}refresh"),
                body(),
            )
            .enabled(!self.busy)
            .into(),
        );
        let Some(snapshot) = self.state.snapshot.as_ref() else {
            if self.state.error.is_none() {
                rows.push(
                    note(
                        "loading",
                        e.optional_text("settings.native.loading", "Loading settings…"),
                    )
                    .into(),
                );
            }
            return rows;
        };
        if snapshot.outputs.is_empty() {
            rows.push(
                note(
                    "no-monitors",
                    label_or(e, "error.no-monitors", "No monitors detected."),
                )
                .into(),
            );
            return rows;
        }
        if !snapshot.pending.token.is_empty() {
            rows.push(note("busy", display_busy(e)).into());
        }
        let locked = self.locked(snapshot);
        let monitors = snapshot
            .outputs
            .iter()
            .map(|output| {
                nk::ListBoxOption::new(format!(
                    "{} · {} {} · {}",
                    output.number, output.make, output.model, output.connector
                ))
            })
            .collect();
        rows.push(
            nk::ListBox::new(
                "display/output",
                label_or(e, "group.all", "All displays"),
                "display:output",
                monitors,
                body(),
            )
            .selected(
                snapshot
                    .outputs
                    .iter()
                    .position(|output| output.id == self.selected),
            )
            .into(),
        );
        let projection = label_or(e, "native.projection", "Projection mode");
        rows.push(
            nk::Label::new(
                "display/projection-title",
                projection,
                types.style(Type::Body, Weight::Medium),
            )
            .into(),
        );
        let choices = PRESETS
            .iter()
            .map(|(key, choice, fallback)| {
                nk::ListBoxOption::new(label_or(e, &format!("native.{key}"), fallback))
                    .enabled(preset(snapshot, *choice).is_ok())
            })
            .collect();
        rows.push(
            nk::ListBox::new(
                PROJECTION,
                projection,
                format!("{PREFIX}projection"),
                choices,
                body(),
            )
            .selected(self.current_projection())
            .enabled(!locked)
            .into(),
        );
        rows
    }
}

/// The selector's list of projections; its row `n` is `display/projection/<n>`.
pub(crate) const PROJECTION: &str = "display/projection";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::tests::{Fixture, wait};

    /// The diagram and the presets that rearrange it sit in one card under their heading, as
    /// every titled group of Settings does, and the chosen display's settings are a section.
    #[test]
    fn the_arrangement_is_a_card_holding_its_diagram_and_presets() {
        use nk::ViewState;
        use nk_platform::portal::Appearance;
        use nk_text::{FontSet, ParleyBackend};
        use std::sync::Arc;
        let fixture = Fixture::new();
        let mut page = Display {
            client: Some(fixture.client()),
            ..Display::default()
        };
        wait(|| {
            page.poll();
            page.state.snapshot.is_some() && page.draft.is_some()
        });
        let exports = Exports::load(&Exports::root()).unwrap();
        let look = nk::WindowStyle::load(
            &exports,
            &Appearance {
                accent: [0., 136. / 255., 1.],
                dark: true,
                reduce_transparency: false,
                window_background: "tinted".into(),
                reduced_motion: true,
                font: "Inter 11".into(),
                text_scale: 1.,
            },
        )
        .unwrap();
        let fonts = Arc::new(FontSet::discover_required().unwrap());
        let mut text = ParleyBackend::with_system_fonts(fonts.clone()).unwrap();
        let host = Window::new(
            look,
            "Display",
            Box::new(ParleyBackend::with_system_fonts(fonts).unwrap()),
            nk::Glyphs::new(
                nk_icons::Icons::new("", &[], &crate::exports::icon_reference()).unwrap(),
            ),
            true,
        );
        let content: Node = nk::Column::new("display/page", page.rows(&host, &exports).unwrap())
            .gap(nk::Section::SPACING)
            .into();
        let look = host.look();
        let mut state = ViewState::new(0);
        state.layout(
            &content,
            (640., 2000.),
            1.,
            look.tokens.with_types(&look.types),
            &mut text,
            std::time::Instant::now(),
        );
        let rect = |key: &str| state.rect(&key.into()).unwrap_or_else(|| panic!("{key}"));
        let inside = |outer: [f64; 4], inner: [f64; 4]| {
            inner[0] > outer[0]
                && inner[1] > outer[1]
                && inner[0] + inner[2] < outer[0] + outer[2]
                && inner[1] + inner[3] < outer[1] + outer[3]
        };
        let card = rect("display/arrangement");
        let heading = rect("display/arrangement-title");
        assert!(
            heading[1] + heading[3] <= card[1],
            "the heading is over the card"
        );
        assert!(
            inside(card, rect("display/diagram")),
            "the diagram is in the card"
        );
        assert!(
            inside(card, rect("display/presets")),
            "the presets are in the card"
        );
        let hint = rect("display/arrangement-hint");
        assert!(
            card[1] + card[3] <= hint[1],
            "the hint is a note under the card"
        );
        // Refresh is as wide as its button and sits at the page's end.
        let refresh = rect("display/refresh");
        assert!(
            refresh[2] < 320.,
            "refresh is not a bar across the page: {refresh:?}"
        );
        assert_eq!(refresh[0] + refresh[2], 640.);
        let output = rect("display/output-settings/group");
        assert!(rect("display/output-title")[1] < output[1]);
        assert!(hint[1] + hint[3] < output[1]);
    }

    /// The selector previews a projection as soon as it is chosen, as Apply's draft is
    /// previewed; the one the outputs are in already is no change and sends nothing.
    #[test]
    fn the_selector_previews_a_chosen_projection_at_once() {
        let fixture = Fixture::new();
        let mut page = Display {
            client: Some(fixture.client()),
            ..Display::default()
        };
        wait(|| {
            page.poll();
            page.state.snapshot.is_some()
        });
        // Both outputs on, the panel internal: extended, the third projection.
        assert_eq!(page.current_projection(), Some(2));
        let choose = |page: &mut Display, index| {
            let action = Activated {
                key: format!("{PROJECTION}/{index}").into(),
                action: "display:projection".into(),
                value: Some(Value::Index(index)),
            };
            assert!(page.activate(&action, false, (300., 150.), 12., None));
        };
        // A command sent makes the page busy at once, before its worker reaches Display1.
        choose(&mut page, 2);
        assert!(!page.busy, "the projection in use was sent");
        choose(&mut page, 1);
        assert!(page.busy, "the chosen projection was not sent");
        wait(|| {
            page.poll();
            !page.busy
                && fixture
                    .fake
                    .calls
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|call| call == "cancel")
        });
        assert_eq!(
            &*fixture.fake.calls.lock().unwrap(),
            &["validate", "preview", "cancel"]
        );
    }

    #[test]
    fn a_change_applies_at_once_but_typing_and_a_moving_drag_wait() {
        let action = |name: &str, value| Activated {
            key: name.into(),
            action: format!("display:{name}"),
            value,
        };
        for name in [
            "mode",
            "scale",
            "rotation",
            "vrr",
            "enabled",
            "primary",
            "before",
            "after",
            "position",
            "preset:extend",
        ] {
            assert!(Display::previews(&action(name, None), false), "{name}");
        }
        for name in ["x", "y", "identify", "output", "refresh", "brightness"] {
            assert!(!Display::previews(&action(name, None), false), "{name}");
        }
        let moved = || Some(Value::Displacement(-10., 12.));
        assert!(!Display::previews(
            &action("diagram:external", moved()),
            true
        ));
        assert!(Display::previews(
            &action("diagram:external", moved()),
            false
        ));
        let still = Some(Value::Displacement(0., 0.));
        assert!(!Display::previews(
            &action("diagram:external", still),
            false
        ));
    }

    #[test]
    fn a_refused_change_shows_the_screen_as_it_is() {
        let fixture = Fixture::new();
        fixture
            .fake
            .preview_error
            .store(1, std::sync::atomic::Ordering::Release);
        let mut page = Display {
            client: Some(fixture.client()),
            ..Display::default()
        };
        wait(|| {
            page.poll();
            page.state.snapshot.is_some()
        });
        for (name, value) in [("output", 1), ("mode", 1)] {
            let action = Activated {
                key: name.into(),
                action: format!("display:{name}"),
                value: Some(Value::Index(value)),
            };
            assert!(page.activate(&action, false, (300., 150.), 12., None));
        }
        assert!(page.busy, "the chosen mode was not sent");
        wait(|| {
            page.poll();
            !page.busy && page.state.error.is_some()
        });
        assert_eq!(
            page.draft.as_ref(),
            page.state.snapshot.as_ref().map(|s| &s.layout),
            "the refused mode is still shown as if chosen"
        );
    }

    #[test]
    fn a_change_previews_at_once_and_page_lifetime_shares_the_display_lease() {
        let fixture = Fixture::new();
        let mut page = Display {
            client: Some(fixture.client()),
            ..Display::default()
        };
        wait(|| {
            page.poll();
            page.state.snapshot.is_some()
        });
        let activate = |page: &mut Display, name: &str, value| {
            let action = Activated {
                key: name.into(),
                action: format!("display:{name}"),
                value,
            };
            assert!(page.activate(&action, false, (300., 150.), 12., None));
        };
        activate(&mut page, "output", Some(Value::Index(1)));
        // Typing in X waits for Enter: nothing is sent yet.
        activate(&mut page, "x", Some(Value::Text("1300".into())));
        assert_eq!(page.draft.as_ref().unwrap().outputs[1].x, 1300);
        assert!(!page.busy);
        assert!(fixture.fake.calls.lock().unwrap().is_empty());

        // A mode chosen is applied at once, with what was typed.
        activate(&mut page, "mode", Some(Value::Index(1)));
        assert!(page.busy, "the chosen mode was not sent");
        wait(|| {
            page.poll();
            !page.busy
                && page.state.owned.is_none()
                && fixture
                    .fake
                    .calls
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|call| call == "cancel")
        });
        assert!(page.state.owned.is_none());
        assert_eq!(
            &*fixture.fake.calls.lock().unwrap(),
            &["validate", "preview", "cancel"]
        );

        let sender = fixture.fake.sender.lock().unwrap().clone();
        drop(page);
        let bus = zbus::blocking::fdo::DBusProxy::new(&fixture.service).unwrap();
        wait(|| {
            !bus.name_has_owner(sender.as_str().try_into().unwrap())
                .unwrap()
        });
    }
}

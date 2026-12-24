//! A window drawn on its own into a texture of ours — its surfaces, popups, corners, controls or
//! title bar, line and shadow, as the screen shows them — so it can be drawn scaled and faded
//! as ONE picture (wm/motion.rs): a window opening, drawn again every frame of it, and one
//! closing, drawn once as it was when its app destroyed it (its surfaces go right after).
//!
//! What a picture leaves out: the blur behind a translucent window, which samples the screen
//! behind it, and here there is nothing behind it. The glass a client declares
//! (`nidara-material-v1`) lies over the window itself and is kept for a capture (`take`'s
//! `glass`); an opening or closing window is drawn in pictures instead (render/forming.rs):
//! what lies between its glasses (`take_layers`), with each glass where it is among them —
//! drawn live and forming as it opens, kept from its last frame and dissolving as it closes. A menu coming or going is pictured alone (`take_surface`), its glass the same.
//!
//! Drawn with the GL renderer underneath (`HyaloRenderer::gles`, the GPU that renders), like a
//! screenshot: on tty the surfaces are imported for it first (`import_surface_tree`), as for a
//! window capture (capture.rs).

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            Bind, Color32F, Offscreen,
            damage::OutputDamageTracker,
            element::{Element, Id, Kind, RenderElement},
            gles::{GlesRenderer, GlesTexProgram, GlesTexture, Uniform, UniformName, UniformType, UniformValue},
            utils::{CommitCounter, import_surface_tree},
        },
    },
    desktop::{PopupManager, Window},
    utils::{Buffer as BufferCoords, Logical, Physical, Point, Rectangle, Scale, Size, Transform, user_data::UserDataMap},
};

use super::{HyaloRenderer, OutputElement, Scene};

/// A picture of a window.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub texture: GlesTexture,
    /// The texture's size, physical px.
    pub size: Size<i32, Physical>,
    /// Where the window's whole box (its title bar included) is in it, physical px: around
    /// it, room for its shadow.
    pub frame: Rectangle<f64, Physical>,
    /// The scale it was drawn at (its output's).
    pub scale: f64,
    /// Which picture it is, for the damage tracker; its commit moves on every time it is
    /// drawn, since it is drawn faded a little further each frame.
    pub id: Id,
    pub commit: std::cell::Cell<CommitCounter>,
    /// What lies on the glass (`take_layers`, `take_surface`): the glass panes it may lie
    /// on, each its box (x, y, w, h) then its corner radius, texture px — where the lens works.
    pub panels: Vec<[f32; 5]>,
}

/// Room around the box for its line and its shadow, logical px.
fn margin(cfg: &crate::config::WindowsConfig) -> f64 {
    let s = &cfg.shadow;
    let reach = |l: &crate::config::ShadowLook| l.range + l.offset.abs();
    cfg.border.width + reach(&s.active).max(reach(&s.inactive)) + 2.0
}

/// `window` alone at `scale`, as it is now.
/// `glass`: a capture (capture.rs) — the glass the window lays over itself kept (its sidebar,
/// its header's buttons, its controls), and the wallpaper drawn behind it, so its background
/// at any level and its blur come out as on the screen. An opening or closing window's picture leaves it out: there its glass is
/// drawn live, over the screen (render/mod.rs).
pub fn take(gles: &mut GlesRenderer, scene: &Scene<'_>, window: &Window, scale: f64, glass: bool) -> Result<Snapshot, String> {
    let (m, frame, pad, size, mut elements) = drawn(gles, scene, window, scale)?;
    // What samples the screen behind the window goes: the screen is not in this picture. Its
    // own glass lies over the window, whose background and content are drawn first here.
    elements.retain(|e| match e {
        OutputElement::Glass(_) => glass,
        OutputElement::Scrim(_) => false,
        _ => true,
    });
    // A capture: behind the window, the wallpaper of its output where the window lies on it,
    // so a tinted or translucent background is mixed and blurred with it as on the screen —
    // and nothing of the other windows behind it.
    if glass
        && let Some(output) = scene.wm.workspaces.get(&m.workspace).and_then(|w| scene.space.outputs().find(|o| o.name() == w.output))
        && let Some(geo) = scene.space.output_geometry(output)
    {
        let at = Point::<f64, Logical>::from((pad - (frame.loc.x - f64::from(geo.loc.x)), pad - (frame.loc.y - f64::from(geo.loc.y))));
        let pixels = geo.size.to_f64().to_physical_precise_round(scale);
        elements.extend(
            super::wallpaper::elements(gles, output, geo.size, pixels, at.to_physical(scale), scene.when, scene.reduce_motion)
                .into_iter()
                .map(OutputElement::Wallpaper),
        );
    }
    picture(gles, &elements, size, scale, frame, pad, Vec::new())
}

/// A minimized window as it was last seen (wm/minimize.rs): it and its dialogs, cut to its
/// shape and as see-through as it was, with nothing of what lay behind — whatever is behind it
/// shows through wherever it is drawn. What is left of a window once it is small: what goes the
/// last of the way into the dock, what the dock shows (capture.rs) and what sets out from it.
#[derive(Debug, Clone)]
pub struct Kept {
    /// The same picture, each half the one before, from half the window's size down: drawn
    /// small from a big one, a linear filter skips most of it and shimmers.
    levels: Vec<Snapshot>,
}

impl Kept {
    /// Drawn smaller than this, a moving window is its picture; bigger, the window itself.
    pub const SMALL: f64 = 0.5;
    /// Once it is in the dock: the most a dock shows of it, not a window's worth of memory.
    const AT_REST: i32 = 512;

    /// The picture for a box `width` px wide.
    pub fn at(&self, width: f64) -> &Snapshot {
        self.levels.iter().rev().find(|l| f64::from(l.size.w) >= width).unwrap_or(&self.levels[0])
    }

    pub fn rest(&mut self) {
        let big = self.levels.iter().filter(|l| l.size.w.max(l.size.h) > Self::AT_REST).count();
        self.levels.drain(..big.min(self.levels.len() - 1));
    }
}

pub fn keep(gles: &mut GlesRenderer, scene: &Scene<'_>, window: &Window, scale: f64) -> Result<Kept, String> {
    let m = scene.wm.by_window(window).ok_or("not a window of ours")?;
    let frame = m.frame().to_f64();
    let size: Size<i32, Physical> = frame.size.to_physical_precise_round(scale);
    if size.w <= 0 || size.h <= 0 {
        return Err("an empty window".into());
    }
    let mut elements: Vec<OutputElement<GlesRenderer>> = Vec::new();
    let dialogs = scene.wm.windows.iter().rev().filter(|d| d.id != m.id && scene.wm.within(d, m.id));
    for of in dialogs.chain(std::iter::once(m)) {
        let Some(surface) = crate::wm::surface_of(&of.window) else { continue };
        import_surface_tree(gles, &surface).map_err(|e| format!("{e:?}"))?;
        for (popup, _) in PopupManager::popups_for_surface(&surface) {
            import_surface_tree(gles, popup.wl_surface()).map_err(|e| format!("{e:?}"))?;
        }
        let place = crate::wm::minimize::Placement { origin: of.frame().to_f64().loc - frame.loc, scale: 1.0 };
        super::push_window(&mut elements, gles, scene, &of.window, Some(place), Point::from((0, 0)), Scale::from(scale), size);
    }
    // The blur of what is behind the window, its lowest glass: there is nothing behind it here.
    if matches!(elements.last(), Some(OutputElement::Glass(_))) {
        elements.pop();
    }
    let elements: Vec<_> = elements
        .into_iter()
        .filter(|e| !matches!(e, OutputElement::Scrim(_)))
        .map(|e| match e {
            // The screen's glass answers what is behind it there, not what this shows.
            OutputElement::Glass(g) => OutputElement::Glass(g.measuring_nothing()),
            e => e,
        })
        .collect();
    let whole = |s: Size<i32, Physical>| Rectangle::from_size(s.to_f64());
    let logical = |s: Size<i32, Physical>| Rectangle::<f64, Logical>::from_size(s.to_f64().to_logical(scale));
    // How see-through it is, its own glass included, which writes no alpha: the same drawn over
    // black and over white, and what changes between them is what lets the light through.
    let program = matte_program(gles).ok_or("no matte shader")?;
    let mut over = |light: f32| picture_over(gles, &elements, size, scale, logical(size), 0.0, Vec::new(), Color32F::new(light, light, light, 1.0));
    let (black, white) = (over(0.0)?, over(1.0)?);
    let pass = |of: &Snapshot, white: bool| {
        let mut e = SnapshotElement::still(of, whole(size), 1.0, 1.0);
        e.matte = Some((program.clone(), white));
        OutputElement::Snapshot(e)
    };
    let seen = picture(gles, &[pass(&white, true), pass(&black, false)], size, scale, logical(size), 0.0, Vec::new())?;
    let rounded = m.rounded && m.fullscreen != crate::wm::Fullscreen::Fullscreen;
    let radius = if rounded { scene.windows.rounding * scale } else { 0.0 };
    let cut = SnapshotElement::still(&seen, whole(size), 1.0, 1.0).with_corners(
        super::window::rounded_program(gles),
        whole(size),
        radius,
        scene.windows.rounding_power,
    );
    let mut levels = vec![picture(gles, &[OutputElement::Snapshot(cut)], size, scale, logical(size), 0.0, Vec::new())?];
    while let Some(last) = levels.last().filter(|l| l.size.w.min(l.size.h) > 32) {
        let half = Size::<i32, Physical>::from(((last.size.w + 1) / 2, (last.size.h + 1) / 2));
        let small = SnapshotElement::still(last, whole(half), 1.0, 1.0);
        levels.push(picture(gles, &[OutputElement::Snapshot(small)], half, scale, logical(half), 0.0, Vec::new())?);
    }
    if levels.len() > 1 {
        levels.remove(0);
    }
    Ok(Kept { levels })
}

/// A window between its glasses (render/forming.rs): what lies in front of each of its glasses,
/// front to back, then what lies behind the last — so a window opening or closing can be drawn
/// with its glass live between them, each glass where it is in the window. One split at its
/// lowest glass is not enough: what a sidebar's glass covers of the window behind it (its main
/// pane's own background) came out in FRONT of that glass, darkening it and hiding what is on
/// it until the window had opened.
pub struct Layers {
    /// What lies in front of each glass, front to back: [i] in front of glass i and behind
    /// glass i − 1.
    pub stretches: Vec<Stretch>,
    /// What lies behind every glass: the window's own picture.
    pub under: Snapshot,
    /// Its glass as it was, texture px — what a closing window's glass is drawn from once its
    /// app has destroyed it.
    pub glass: Vec<super::GlassElement>,
}

/// The stretch of a window between two of its glasses (None: nothing there).
#[derive(Debug)]
pub struct Stretch {
    /// What lies on the glass behind it — text, icons: it comes and goes with the content.
    pub content: Option<Snapshot>,
    /// The window's own body there — its fill, its border, its shadow (`Decor`), behind that
    /// content: it comes and goes with the window. A tinted window's fill lies in front of the
    /// blur behind it, its lowest glass; taken as content, the window showed clear until it
    /// had opened (headless, tinted, 2026-11-21).
    pub body: Option<Snapshot>,
}

/// `window` in layers between its glasses (`Layers`).
pub fn take_layers(gles: &mut GlesRenderer, scene: &Scene<'_>, window: &Window, scale: f64) -> Result<Layers, String> {
    let (_, frame, pad, size, elements) = drawn(gles, scene, window, scale)?;
    let mut panels = Vec::new();
    let mut glass = Vec::new();
    // Each stretch as (content, body); the last, behind every glass, whole.
    type Segment = (Vec<OutputElement<GlesRenderer>>, Vec<OutputElement<GlesRenderer>>);
    let mut segments: Vec<Segment> = vec![Default::default()];
    for e in elements {
        match e {
            OutputElement::Glass(g) => {
                for (r, radius) in g.shape_boxes() {
                    panels.push([r.loc.x as f32, r.loc.y as f32, r.size.w as f32, r.size.h as f32, radius as f32]);
                }
                glass.push(g);
                segments.push(Default::default());
            }
            // What samples the screen, or veils it: drawn live, or not at all.
            OutputElement::Scrim(_) | OutputElement::Fade(_) => {}
            e @ OutputElement::Decor(_) => segments.last_mut().unwrap().1.push(e),
            e => segments.last_mut().unwrap().0.push(e),
        }
    }
    let (mut content, body) = segments.pop().unwrap();
    content.extend(body);
    // Taken even empty: a window whose lowest glass is its whole back has nothing behind it,
    // and its going is placed by this picture.
    let under = picture(gles, &content, size, scale, frame, pad, panels.clone())?;
    let mut stretches = Vec::new();
    for (content, body) in &segments {
        let mut take = |e: &Vec<_>| (!e.is_empty()).then(|| picture(gles, e, size, scale, frame, pad, panels.clone())).transpose();
        stretches.push(Stretch { content: take(content)?, body: take(body)? });
    }
    Ok(Layers { stretches, under, glass })
}

/// The window drawn as at `place`, its elements front to back, with its box and the room
/// around it.
#[allow(clippy::type_complexity)]
fn drawn<'s>(
    gles: &mut GlesRenderer,
    scene: &'s Scene<'_>,
    window: &Window,
    scale: f64,
) -> Result<(&'s crate::wm::Managed, Rectangle<f64, Logical>, f64, Size<i32, Physical>, Vec<OutputElement<GlesRenderer>>), String> {
    let m = scene.wm.by_window(window).ok_or("not a window of ours")?;
    let surface = crate::wm::surface_of(window).ok_or("no surface yet")?;
    import_surface_tree(gles, &surface).map_err(|e| format!("{e:?}"))?;
    for (popup, _) in PopupManager::popups_for_surface(&surface) {
        import_surface_tree(gles, popup.wl_surface()).map_err(|e| format!("{e:?}"))?;
    }
    let frame = m.frame().to_f64();
    let pad = margin(scene.windows);
    let logical: Size<f64, Logical> = (frame.size.w + 2.0 * pad, frame.size.h + 2.0 * pad).into();
    let size = logical.to_physical_precise_round(scale);
    if size.w <= 0 || size.h <= 0 {
        return Err("an empty window".into());
    }
    let mut elements: Vec<OutputElement<GlesRenderer>> = Vec::new();
    let place = crate::wm::minimize::Placement { origin: (pad, pad).into(), scale: 1.0 };
    super::push_window(&mut elements, gles, scene, window, Some(place), Point::from((0, 0)), Scale::from(scale), size);
    Ok((m, frame, pad, size, elements))
}

/// `elements` drawn into a texture of `size`.
fn picture(
    gles: &mut GlesRenderer,
    elements: &[OutputElement<GlesRenderer>],
    size: Size<i32, Physical>,
    scale: f64,
    frame: Rectangle<f64, Logical>,
    pad: f64,
    panels: Vec<[f32; 5]>,
) -> Result<Snapshot, String> {
    picture_over(gles, elements, size, scale, frame, pad, panels, Color32F::TRANSPARENT)
}

#[allow(clippy::too_many_arguments)]
fn picture_over(
    gles: &mut GlesRenderer,
    elements: &[OutputElement<GlesRenderer>],
    size: Size<i32, Physical>,
    scale: f64,
    frame: Rectangle<f64, Logical>,
    pad: f64,
    panels: Vec<[f32; 5]>,
    over: Color32F,
) -> Result<Snapshot, String> {
    let mut texture: GlesTexture = gles.create_buffer(Fourcc::Abgr8888, (size.w, size.h).into()).map_err(|e| e.to_string())?;
    let mut tracker = OutputDamageTracker::new(size, scale, Transform::Normal);
    {
        let mut fb = gles.bind(&mut texture).map_err(|e| e.to_string())?;
        tracker
            .render_output(gles, &mut fb, 0, elements, over)
            .map_err(|e| format!("{e:?}"))?;
    }
    let frame = Rectangle::new(Point::<f64, Logical>::from((pad, pad)).to_physical(scale), frame.size.to_physical(scale));
    Ok(Snapshot { texture, size, frame, scale, id: Id::new(), commit: Default::default(), panels })
}

/// A picture drawn on screen: its window's box at `frame` (output physical px) scaled about
/// its middle by `k`, faded to `alpha`.
#[derive(Debug)]
pub struct SnapshotElement {
    id: Id,
    commit: CommitCounter,
    texture: GlesTexture,
    size: Size<i32, Physical>,
    geometry: Rectangle<i32, Physical>,
    alpha: f32,
    lens: Option<(GlesTexProgram, Vec<Uniform<'static>>)>,
    /// Its corners cut: the box, its radius and its curve, output px.
    cut: Option<(GlesTexProgram, Rectangle<f64, Physical>, f64, f64)>,
    /// Half of how see-through a picture is (`keep`): it over white, or else over black.
    matte: Option<(GlesTexProgram, bool)>,
}

/// A desktop of `output` in small — its wallpaper and its windows where they are — in a
/// texture `size` px wide and high, drawn at twice that so a window's text does not shimmer
/// (wm/overview.rs). Its picture is kept on the output and drawn again only when something in
/// it changed.
pub fn desktop(
    gles: &mut GlesRenderer,
    scene: &Scene<'_>,
    output: &smithay::output::Output,
    desktop: i32,
    size: Size<i32, Physical>,
) -> Result<Snapshot, String> {
    struct Kept(std::cell::RefCell<std::collections::HashMap<i32, (String, Snapshot)>>);
    output.user_data().insert_if_missing(|| Kept(Default::default()));
    let kept = &output.user_data().get::<Kept>().unwrap().0;
    let geo = scene.space.output_geometry(output).ok_or("no output")?;
    let scale = output.current_scale().fractional_scale();
    let px = Size::<i32, Physical>::from((size.w * 2, size.h * 2));
    let k = px.w as f64 / scale / geo.size.w.max(1) as f64;
    let windows: Vec<_> = scene.wm.on_workspace(desktop).collect();
    let mut key = format!("{px:?} {scale} {:?}", super::wallpaper::shown_as(output));
    for m in &windows {
        let Some(surface) = crate::wm::surface_of(&m.window) else { continue };
        key.push_str(&format!(" {} {:?} {:?}", m.id, m.frame(), scene.wm.focused == Some(m.id)));
        smithay::wayland::compositor::with_surface_tree_downward(
            &surface,
            (),
            |_, _, _| smithay::wayland::compositor::TraversalAction::DoChildren(()),
            |_, states, _| {
                if let Some(s) = states.data_map.get::<smithay::backend::renderer::utils::RendererSurfaceStateUserData>() {
                    key.push_str(&format!(" {:?}", s.lock().unwrap().current_commit()));
                }
            },
            |_, _, _| true,
        );
    }
    if let Some((_, picture)) = kept.borrow().get(&desktop).filter(|(k, _)| *k == key) {
        return Ok(picture.clone());
    }
    let mut elements = Vec::new();
    for m in windows.iter().rev() {
        let Some(surface) = crate::wm::surface_of(&m.window) else { continue };
        import_surface_tree(gles, &surface).map_err(|e| format!("{e:?}"))?;
        let origin = (m.frame().loc - geo.loc).to_f64().upscale(k);
        let place = crate::wm::minimize::Placement { origin, scale: k };
        super::push_window(&mut elements, gles, scene, &m.window, Some(place), Point::from((0, 0)), Scale::from(scale), px);
    }
    elements.retain(|e| !matches!(e, OutputElement::Scrim(_)));
    let card = super::wallpaper::Card { rect: Rectangle::from_size(px.to_f64()), radius: 0.0, exponent: 2.0, miniature: true };
    let pixels = geo.size.to_f64().to_physical_precise_round(scale);
    elements.extend(super::wallpaper::card(gles, output, geo.size, pixels, card, scene.when, scene.reduce_motion).into_iter().map(OutputElement::Wallpaper));
    let mut taken = picture(gles, &elements, px, scale, Rectangle::from_size(px.to_f64().to_logical(scale)), 0.0, Vec::new())?;
    // One id for a desktop's picture, whichever drawing of it: its commit says it changed.
    if let Some((_, before)) = kept.borrow().get(&desktop) {
        let mut commit = before.commit.get();
        commit.increment();
        taken.id = before.id.clone();
        taken.commit.set(commit);
    }
    kept.borrow_mut().insert(desktop, (key, taken.clone()));
    Ok(taken)
}

/// A picture of `surface`'s tree alone (a menu), its glass left out — the glass is drawn live,
/// forming — and its glass shapes as the lens's panels.
pub fn take_surface(
    gles: &mut GlesRenderer,
    surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    scale: f64,
    when: std::time::Instant,
) -> Result<Snapshot, String> {
    import_surface_tree(gles, surface).map_err(|e| format!("{e:?}"))?;
    let bbox = smithay::desktop::utils::bbox_from_surface_tree(surface, (0, 0));
    let size = bbox.size.to_f64().to_physical_precise_round(scale);
    if size.w <= 0 || size.h <= 0 {
        return Err("an empty surface".into());
    }
    let mut texture: GlesTexture = gles.create_buffer(Fourcc::Abgr8888, (size.w, size.h).into()).map_err(|e| e.to_string())?;
    let elements: Vec<smithay::backend::renderer::element::surface::WaylandSurfaceRenderElement<GlesRenderer>> =
        smithay::backend::renderer::element::surface::render_elements_from_surface_tree(
            gles,
            surface,
            Point::from((0, 0)),
            Scale::from(scale),
            1.0,
            Kind::Unspecified,
        );
    let mut tracker = OutputDamageTracker::new(size, scale, Transform::Normal);
    {
        let mut fb = gles.bind(&mut texture).map_err(|e| e.to_string())?;
        tracker
            .render_output(gles, &mut fb, 0, &elements, Color32F::new(0.0, 0.0, 0.0, 0.0))
            .map_err(|e| format!("{e:?}"))?;
    }
    let mut panels = Vec::new();
    for g in super::GlassElement::for_surface(surface, Point::from((0, 0)), Scale::from(scale), size, when) {
        for (r, radius) in g.shape_boxes() {
            panels.push([r.loc.x as f32, r.loc.y as f32, r.size.w as f32, r.size.h as f32, radius as f32]);
        }
    }
    let frame = Rectangle::from_size(size.to_f64());
    Ok(Snapshot { texture, size, frame, scale, id: Id::new(), commit: Default::default(), panels })
}

/// Where a point of `snapshot` lands on screen when it is drawn at `frame` scaled by
/// `k` (as `SnapshotElement::new` places it): `loc + q × f`.
pub fn placement(snapshot: &Snapshot, frame: Rectangle<f64, Physical>, k: f64) -> (Point<f64, Physical>, (f64, f64)) {
    let fx = frame.size.w / snapshot.frame.size.w.max(1.0) * k;
    let fy = frame.size.h / snapshot.frame.size.h.max(1.0) * k;
    let centre = frame.loc + frame.size.to_point().downscale(2.0);
    let box_centre = snapshot.frame.loc + snapshot.frame.size.to_point().downscale(2.0);
    (Point::from((centre.x - box_centre.x * fx, centre.y - box_centre.y * fy)), (fx, fy))
}

impl SnapshotElement {
    pub fn new(
        snapshot: &Snapshot,
        frame: Rectangle<f64, Physical>,
        k: f64,
        alpha: f64,
    ) -> Self {
        let mut commit = snapshot.commit.get();
        commit.increment();
        snapshot.commit.set(commit);
        Self::still(snapshot, frame, k, alpha)
    }

    /// The picture's corners cut.
    pub fn with_corners(mut self, program: Option<GlesTexProgram>, frame: Rectangle<f64, Physical>, radius: f64, exponent: f64) -> Self {
        self.cut = program.map(|p| (p, frame, radius, exponent));
        self
    }

    /// `new`, for a picture that is the same as in the last frame unless it was taken again.
    pub fn still(snapshot: &Snapshot, frame: Rectangle<f64, Physical>, k: f64, alpha: f64) -> Self {
        // The picture's box lands on `frame` scaled about its middle: a point `q` of the
        // picture goes to `centre + (q − box centre) × k × (frame / box)`.
        let fx = frame.size.w / snapshot.frame.size.w.max(1.0) * k;
        let fy = frame.size.h / snapshot.frame.size.h.max(1.0) * k;
        let centre = frame.loc + frame.size.to_point().downscale(2.0);
        let box_centre = snapshot.frame.loc + snapshot.frame.size.to_point().downscale(2.0);
        let loc = Point::<f64, Physical>::from((centre.x - box_centre.x * fx, centre.y - box_centre.y * fy));
        let size = Size::<f64, Physical>::from((snapshot.size.w as f64 * fx, snapshot.size.h as f64 * fy));
        let geometry = Rectangle::new(loc.to_i32_round(), size.to_i32_round());
        Self {
            id: snapshot.id.clone(),
            commit: snapshot.commit.get(),
            texture: snapshot.texture.clone(),
            size: snapshot.size,
            geometry,
            alpha: alpha.clamp(0.0, 1.0) as f32,
            lens: None,
            cut: None,
            matte: None,
        }
    }

    /// Drawn through a lens over each of the picture's glass panels — magnified by
    /// `1 + grow`, more toward the panel's edges by `pinch` (a pincushion); 0 and 0 = as it is.
    pub fn with_lens(mut self, program: Option<GlesTexProgram>, panels: &[[f32; 5]], px: Size<i32, Physical>, grow: f32, pinch: f32) -> Self {
        let Some(program) = program else { return self };
        if panels.is_empty() || grow <= 0.0 {
            return self;
        }
        let mut m = vec![0.0f32; 16 * LENS_MAT];
        for (i, r) in panels.iter().take(2 * LENS_MAT).enumerate() {
            m[i * 8..i * 8 + 5].copy_from_slice(r);
        }
        let uniforms = vec![
            Uniform::new("panels", UniformValue::Matrix4x4 { matrices: m.chunks(16).map(|c| c.try_into().unwrap()).collect(), transpose: false }),
            Uniform::new("panel_count", panels.len().min(2 * LENS_MAT) as f32),
            Uniform::new("px", (px.w as f32, px.h as f32)),
            Uniform::new("grow", grow),
            Uniform::new("pinch", pinch),
        ];
        self.lens = Some((program, uniforms));
        self
    }
}

const LENS_MAT: usize = 8;
const FS_LENS: &str = r#"#version 100

//_DEFINES_

#if defined(EXTERNAL)
#extension GL_OES_EGL_image_external : require
#endif

precision highp float;
#if defined(EXTERNAL)
uniform samplerExternalOES tex;
#else
uniform sampler2D tex;
#endif

uniform float alpha;
varying vec2 v_coords;

#if defined(DEBUG_FLAGS)
uniform float tint;
#endif

uniform mat4 panels[8];  // two glass shapes a matrix: its box (px), then its corner radius
uniform float panel_count;
uniform vec2 px;          // the picture's size, px
uniform float grow;
uniform float pinch;

// Signed distance to a rounded box of half size `h` and corner `r`: < 0 inside.
float sd_box(vec2 d, vec2 h, float r) {
    vec2 q = abs(d) - h + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

void main() {
    vec2 p = v_coords * px;
    // The smallest glass shape holding this point is the glass it lies on.
    vec4 best = vec4(0.0);
    float radius = 0.0;
    float area = 1e12;
    for (int i = 0; i < 16; i++) {
        if (float(i) >= panel_count) break;
        mat4 m = panels[i / 2];
        bool second = i - (i / 2) * 2 == 1;
        vec4 b = second ? m[2] : m[0];
        float r = second ? m[3].x : m[1].x;
        vec2 h = b.zw * 0.5;
        if (sd_box(p - (b.xy + h), h, min(r, min(h.x, h.y))) < 0.0 && b.z * b.w < area) {
            best = b;
            radius = r;
            area = b.z * b.w;
        }
    }
    vec2 s = p;
    if (area < 1e11) {
        // A bubble: its rim — the glass's own edge — stays where it is, its middle swells by
        // `grow`; what lies near the rim is pressed against it. `pinch` = how flat the swell is.
        vec2 h = best.zw * 0.5;
        vec2 c = best.xy + h;
        float sd = sd_box(p - c, h, min(radius, min(h.x, h.y)));
        float k = clamp(1.0 + sd / min(h.x, h.y), 0.0, 1.0);
        float m = 1.0 / (1.0 + grow);
        s = c + (p - c) * mix(m, 1.0, pow(k, pinch));
    }
    s = s / px;
#if defined(NO_ALPHA)
    vec4 color = vec4(texture2D(tex, s).rgb, 1.0);
#else
    vec4 color = texture2D(tex, s);
#endif
    color = color * alpha;
#if defined(DEBUG_FLAGS)
    if (tint == 1.0)
        color = vec4(0.0, 0.2, 0.0, 0.2) + color * 0.8;
#endif
    gl_FragColor = color;
}
"#;

struct LensProgram(Option<GlesTexProgram>);

/// Over black: its colour, with that colour's own light as alpha. Over white: only what is
/// missing from white, added to it. A pixel the same over both is solid.
const FS_MATTE: &str = r#"#version 100

//_DEFINES_

#if defined(EXTERNAL)
#extension GL_OES_EGL_image_external : require
#endif

precision highp float;
#if defined(EXTERNAL)
uniform samplerExternalOES tex;
#else
uniform sampler2D tex;
#endif

uniform float alpha;
varying vec2 v_coords;

#if defined(DEBUG_FLAGS)
uniform float tint;
#endif

uniform float over_white;

void main() {
    vec3 c = texture2D(tex, v_coords).rgb * alpha;
    float light = dot(c, vec3(1.0 / 3.0));
    gl_FragColor = over_white > 0.5 ? vec4(0.0, 0.0, 0.0, 1.0 - light) : vec4(c, light);
}
"#;

struct MatteProgram(Option<GlesTexProgram>);

fn matte_program(gles: &mut GlesRenderer) -> Option<GlesTexProgram> {
    if let Some(p) = gles.egl_context().user_data().get::<MatteProgram>() {
        return p.0.clone();
    }
    let compiled = gles
        .compile_custom_texture_shader(FS_MATTE, &[UniformName::new("over_white", UniformType::_1f)])
        .map_err(|err| tracing::error!(?err, "the matte shader did not compile"))
        .ok();
    gles.egl_context().user_data().insert_if_missing(|| MatteProgram(compiled.clone()));
    compiled
}

/// The lens shader, compiled once per GL context.
pub fn lens_program(gles: &mut GlesRenderer) -> Option<GlesTexProgram> {
    if let Some(p) = gles.egl_context().user_data().get::<LensProgram>() {
        return p.0.clone();
    }
    let compiled = gles
        .compile_custom_texture_shader(
            FS_LENS,
            &[
                UniformName::new("panels", UniformType::Matrix4x4),
                UniformName::new("panel_count", UniformType::_1f),
                UniformName::new("px", UniformType::_2f),
                UniformName::new("grow", UniformType::_1f),
                UniformName::new("pinch", UniformType::_1f),
            ],
        )
        .map_err(|err| tracing::error!(?err, "the lens shader did not compile"))
        .ok();
    gles.egl_context().user_data().insert_if_missing(|| LensProgram(compiled.clone()));
    compiled
}

impl Element for SnapshotElement {
    fn id(&self) -> &Id {
        &self.id
    }

    fn current_commit(&self) -> CommitCounter {
        self.commit
    }

    fn src(&self) -> Rectangle<f64, BufferCoords> {
        Rectangle::from_size((self.size.w as f64, self.size.h as f64).into())
    }

    fn geometry(&self, _scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.geometry
    }

    fn alpha(&self) -> f32 {
        self.alpha
    }

    fn kind(&self) -> Kind {
        Kind::Unspecified
    }
}

impl<R: HyaloRenderer> RenderElement<R> for SnapshotElement {
    fn draw(
        &self,
        frame: &mut R::Frame<'_, '_>,
        src: Rectangle<f64, BufferCoords>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
        _cache: Option<&UserDataMap>,
    ) -> Result<(), R::Error> {
        let gles = R::gles_frame(frame);
        let mut cut = Vec::new();
        if let Some((_, rect, radius, exponent)) = &self.cut {
            let projection = *gles.projection();
            // Safety: only reads the viewport Smithay set for this frame.
            let fb = gles.with_context(|gl| unsafe { super::glass_gl::fb_size(gl) }).map_err(R::from_gles_error)?;
            cut = super::window::rounded_uniforms(&projection, fb, *rect, *radius, *exponent, Some(*rect));
            cut.push(Uniform::new("ink_count", 0.0f32));
        }
        if let Some((program, white)) = &self.matte {
            use smithay::backend::renderer::gles::ffi;
            // Added to what is there, not laid over it; and Smithay's blending again after.
            let blend = |gles: &mut smithay::backend::renderer::gles::GlesFrame<'_, '_>, onto| {
                // Safety: only the blending of this frame's own context.
                gles.with_context(|gl| unsafe { gl.BlendFunc(ffi::ONE, onto) })
            };
            blend(gles, ffi::ONE).map_err(R::from_gles_error)?;
            let over_white = [Uniform::new("over_white", if *white { 1.0f32 } else { 0.0 })];
            let drawn = gles.render_texture_from_to(&self.texture, src, dst, damage, &[], Transform::Normal, self.alpha, Some(program), &over_white);
            blend(gles, ffi::ONE_MINUS_SRC_ALPHA).map_err(R::from_gles_error)?;
            return drawn.map_err(R::from_gles_error);
        }
        let program = self.lens.as_ref().map(|l| &l.0).or(self.cut.as_ref().map(|c| &c.0));
        gles.render_texture_from_to(
                &self.texture,
                src,
                dst,
                damage,
                opaque_regions,
                Transform::Normal,
                self.alpha,
                program,
                self.lens.as_ref().map_or(&cut[..], |l| &l.1[..]),
            )
            .map_err(R::from_gles_error)
    }
}

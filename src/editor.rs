//! WEIRD FUZZ's window, from NAPKIN "WEIRD FUZZ · mockups": the words of round 4 (`editor/words.rs`: each stage
//! does to its own word what it does to the sound; the words are the faders) under the top bar of round 6
//! (5 "Sound in": a black band whose lower edge is the sound going in; the red line at the foot is what comes out).
//!
//! Here: the top bar, presets, the curves, dragging, the window's size. Laid out at 600 x 360 points and
//! zoomed to the window. No tooltips.

use crate::presets::{self, differs, Library, Preset, FACTORY};
use crate::od::dsp::Rng;
use crate::update_check::{BannerStyle, UpdateCheck};
use crate::{settings, Diode, FuzzParams, Mode};
use nih_plug::prelude::*;
use nih_plug_egui::{create_egui_editor, egui::*, EguiState};
use std::f32::consts::TAU;
use std::sync::Arc;
use std::time::Duration;

mod words;

const LAYOUT_W: f32 = 600.;
const LAYOUT_H: f32 = 360.;
pub const WIDTH: f32 = 600.;
pub const HEIGHT: f32 = 360.;
const MIN_WIDTH: f32 = 450.;
const MAX_WIDTH: f32 = 1500.;

const PAPER: Color32 = Color32::from_rgb(241, 239, 234);
const INK: Color32 = Color32::from_rgb(14, 14, 14);
const SUB: Color32 = Color32::from_rgb(119, 115, 107);
const HOVER: Color32 = Color32::from_rgb(230, 226, 217);
const HOT: Color32 = Color32::from_rgb(255, 59, 31);
/// Lists, banners and BYPASS.
const SHEET: Color32 = Color32::from_rgb(250, 249, 246);

enum Popup {
    None,
    Menu,
    Save(String),
}

struct View {
    library: Library,
    popup: Popup,
    loaded: Option<Preset>,
    rng: Rng,
    words: words::Cache,
    /// The window's width when last looked at, to notice when it is made larger or smaller.
    width: Option<u32>,
}

pub fn create(p: Arc<FuzzParams>) -> Option<Box<dyn Editor>> {
    let window = p.editor_state.clone();
    let library = Library::user();
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.subsec_nanos());
    let view = View { library, popup: Popup::None, loaded: None, rng: Rng::new(seed), words: Default::default(), width: None };
    create_egui_editor(
        p.editor_state.clone(),
        (view, UpdateCheck::new("weird-fuzz", "WEIRD FUZZ", env!("CARGO_PKG_VERSION"))),
        |ctx, (view, _)| opened(ctx, view),
        move |ctx, setter, (view, update)| {
            ctx.request_repaint_after(Duration::from_millis(40));
            let width = window.size().0;
            if view.width.replace(width).is_some_and(|w| w != width) {
                settings::keep_width(width);
            }
            let zoom = zoom_for(width);
            if (ctx.zoom_factor() - zoom).abs() > f32::EPSILON {
                ctx.set_zoom_factor(zoom);
            }
            if view.loaded.is_none() {
                let name = p.preset.read().map(|n| n.trim_end_matches('*').to_string()).unwrap_or_default();
                view.loaded = find(&view.library, &name).or_else(|| Some(presets::capture(&p)));
            }
            // Dev app only: start on a preset, for screenshots.
            #[cfg(feature = "demo")]
            if let Some(n) = std::env::var("FUZZ_PRESET").ok().and_then(|n| n.parse().ok()) {
                std::env::remove_var("FUZZ_PRESET");
                load(setter, &p, view, n);
            }
            window_contents(ctx, setter, &p, view);
            resize_corner(ctx, &window);
            update.show(ctx, BannerStyle { fill: SHEET, ink: INK, accent: HOT, line: INK });
        },
    )
}

fn window_contents(ctx: &Context, setter: &ParamSetter, p: &FuzzParams, view: &mut View) {
    CentralPanel::default().frame(Frame::NONE.fill(PAPER)).show(ctx, |ui| {
        let o = ui.max_rect().min;
        words::show(ui, o, setter, p, &mut view.words);
        header(ui, o, setter, p, view);
    });
}

fn find(library: &Library, name: &str) -> Option<Preset> {
    FACTORY.iter().find(|q| q.name == name).cloned().or_else(|| library.entries.iter().find(|e| e.name == name).map(|e| e.preset.clone()))
}

/// Each time the window opens. The host closes it and opens another, with an egui context of its own, but the
/// `View` stays: pictures made for the old window aren't in the new one, so the words are drawn again.
fn opened(ctx: &Context, view: &mut View) {
    view.words = Default::default();
    view.width = None;
    style(ctx);
}

fn style(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    for (name, bytes) in [
        ("oswald", &include_bytes!("../assets/fonts/oswald-regular.ttf")[..]),
        ("mono", &include_bytes!("../assets/fonts/jetbrains-mono-latin-500-normal.ttf")[..]),
        ("anton", ANTON),
        ("logo", &include_bytes!("../assets/fonts/space-mono-latin-400-normal.ttf")[..]),
    ] {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "oswald".into());
    fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "mono".into());
    for name in ["anton", "logo"] {
        fonts.families.insert(FontFamily::Name(name.into()), vec![name.into(), "oswald".into()]);
    }
    ctx.set_fonts(fonts);
    let mut style = (*ctx.style()).clone();
    style.visuals = Visuals::light();
    ctx.set_style(style);
}

const ANTON: &[u8] = include_bytes!("../assets/fonts/anton-regular.ttf");

/// egui's own widgets (the lists' text field, buttons and scroll bar) in the window's colours.
fn dress(ui: &mut Ui) {
    let v = ui.visuals_mut();
    v.override_text_color = Some(INK);
    v.extreme_bg_color = PAPER;
    v.selection.bg_fill = HOT.gamma_multiply(0.3);
    v.selection.stroke = Stroke::new(1., INK);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
        w.corner_radius = CornerRadius::same(4);
        w.weak_bg_fill = PAPER;
        w.fg_stroke = Stroke::new(1.5, INK);
    }
    v.widgets.hovered.weak_bg_fill = HOVER;
}

fn font(name: &str, size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(name.into()))
}
fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

fn set<P: Param>(setter: &ParamSetter, p: &P, v: P::Plain) {
    setter.begin_set_parameter(p);
    setter.set_parameter(p, v);
    setter.end_set_parameter(p);
}

/// A click on `rect`, with the pointing hand.
fn button(ui: &Ui, rect: Rect, id: impl std::hash::Hash) -> Response {
    ui.interact(rect, Id::new(id), Sense::click()).on_hover_cursor(CursorIcon::PointingHand)
}

/// What a place along a fader (0..1) means.
#[derive(Clone, Copy)]
enum Along {
    /// The parameter's own range.
    Range,
    /// Where in the cycle, in percent.
    Cycle,
    /// RESTART's speed, by where in the cycle it starts again.
    Restart,
}
impl Along {
    fn place(self, p: &FloatParam) -> f32 {
        match self {
            Along::Range => p.preview_normalized(p.value()),
            Along::Cycle => p.value() / 100.,
            Along::Restart => 1. / p.value(),
        }
    }
    fn value(self, p: &FloatParam, x: f32) -> f32 {
        let x = x.clamp(0., 1.);
        match self {
            Along::Range => p.preview_plain(x),
            Along::Cycle => p.preview_plain(p.preview_normalized(x * 100.)),
            Along::Restart => p.preview_plain(p.preview_normalized(1. / x.max(0.01))),
        }
    }
}

/// A fader along `track`, grabbed anywhere in `hit`. The handle jumps to the pointer unless it was grabbed
/// itself; Shift = fine; scroll; double-click resets; with `click`, a click jumps there too.
fn fader(ui: &Ui, setter: &ParamSetter, p: &FloatParam, track: Rect, hit: Rect, along: Along, click: bool) -> Response {
    let resp = ui.interact(hit, Id::new(("fader", p.name())), Sense::click_and_drag());
    let id = resp.id.with("from");
    let at = |x: f32| (x - track.left()) / track.width();
    if resp.drag_started() {
        setter.begin_set_parameter(p);
        let from = ui.input(|i| i.pointer.press_origin()).unwrap_or(hit.center()).x;
        let here = along.place(p);
        let start = if (track.left() + here * track.width() - from).abs() <= 12. { here } else { at(from) };
        ui.data_mut(|d| d.insert_temp(id, (start, from)));
    }
    if resp.dragged() || resp.drag_stopped() {
        if let (Some((x, last)), Some(pos)) = (ui.data(|d| d.get_temp::<(f32, f32)>(id)), resp.interact_pointer_pos()) {
            let fine = if ui.input(|i| i.modifiers.shift) { 0.15 } else { 1. };
            let x = x + (pos.x - last) / track.width() * fine;
            setter.set_parameter(p, along.value(p, x));
            ui.data_mut(|d| d.insert_temp(id, (x, pos.x)));
        }
    }
    if resp.drag_stopped() {
        setter.end_set_parameter(p);
        ui.data_mut(|d| d.remove::<(f32, f32)>(id));
    }
    if resp.double_clicked() {
        set(setter, p, p.default_plain_value());
    } else if click && resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            set(setter, p, along.value(p, at(pos.x)));
        }
    }
    if resp.hovered() {
        let (scroll, shift) = ui.input(|i| (i.raw_scroll_delta.y, i.modifiers.shift));
        if scroll != 0. {
            let step = scroll * if shift { 0.0001 } else { 0.001 };
            set(setter, p, p.preview_plain((p.unmodulated_normalized_value() + step).clamp(0., 1.)));
        }
    }
    resp.on_hover_cursor(CursorIcon::ResizeHorizontal)
}

/// The first stage's parameter in each mode.
fn first(p: &FuzzParams) -> (&FloatParam, Along) {
    match p.mode.value() {
        Mode::Spot => (&p.spot, Along::Cycle),
        Mode::Restart => (&p.speed, Along::Restart),
        Mode::Back => (&p.turn, Along::Cycle),
    }
}
const MODES: [(Mode, &str); 3] = [(Mode::Spot, "SPOT"), (Mode::Restart, "RESTART"), (Mode::Back, "BACK")];

fn crunch_text(p: &FuzzParams) -> String {
    if p.crunch.value() < 0.05 { "off".into() } else { format!("{:.1} dB", p.crunch.value()) }
}

// ---------------------------------------------------------------- what the drawings show

const N: usize = 240;

/// Where each moment of the cycle is read from (0..1, rising), as WOUND winds it round one spot: the
/// phase of the Blaschke factor (z - a) / (1 - conj(a) z), a = 0.8 tight at the spot.
fn winding(spot: f32, tight: f32) -> [f32; N + 1] {
    let r = 0.8 * tight.clamp(0., 1.);
    let (ar, ai) = (r * (TAU * spot).cos(), r * (TAU * spot).sin());
    let mut out = [0f32; N + 1];
    let (mut last, mut turns) = (0f32, 0f32);
    for (i, o) in out.iter_mut().enumerate() {
        let (zr, zi) = ((TAU * i as f32 / N as f32).cos(), (TAU * i as f32 / N as f32).sin());
        // numerator z - a, denominator 1 - conj(a) z
        let (nr, ni) = (zr - ar, zi - ai);
        let (dr, di) = (1. - (ar * zr + ai * zi), -(ar * zi - ai * zr));
        let mut ph = (ni * dr - nr * di).atan2(nr * dr + ni * di) / TAU;
        if i == 0 {
            last = ph;
        }
        while ph + turns - last > 0.5 {
            turns -= 1.;
        }
        while ph + turns - last < -0.5 {
            turns += 1.;
        }
        ph += turns;
        last = ph;
        *o = ph;
    }
    let s = out[0];
    out.map(|v| v - s)
}

/// Where each moment of the cycle is read from in the mode chosen, for the first pass or the second.
fn path(p: &FuzzParams, second: bool) -> [f32; N + 1] {
    match p.mode.value() {
        Mode::Spot => {
            let spot = p.spot.value() / 100.;
            winding(if second { (spot + crate::fuzz::SECOND).fract() } else { spot }, p.tight.value() / 100.)
        }
        Mode::Restart => std::array::from_fn(|i| (i as f32 / N as f32 * p.speed.value()).fract()),
        Mode::Back => {
            let t = crate::fuzz::turn_at(p.turn.value() / 100., second);
            std::array::from_fn(|i| {
                let u = i as f32 / N as f32;
                if u < t { u / t } else { (1. - u) / (1. - t) }
            })
        }
    }
}

/// One plucked cycle, 0..1.
fn pluck(u: f32) -> f32 {
    let u = u.rem_euclid(1.);
    (1..9).map(|k| (TAU * k as f32 * u + 0.35 * k as f32).sin() / (k as f32).powf(1.25)).sum::<f32>() / 1.9
}

/// The sound going in.
fn dry() -> [f32; N + 1] {
    let mut v = std::array::from_fn(|i| pluck(i as f32 / N as f32));
    peak1(&mut v);
    v
}

fn clip(x: f32, db: f32, ge: bool) -> f32 {
    if db < 0.05 {
        return x;
    }
    let g = 10f32.powf(db / 20.);
    let (up, down) = if ge { (1.0, 0.8) } else { (1.2, 0.8) };
    let y = if x > 0. { (g * x * up).tanh() / up } else { (g * x * down).tanh() / down };
    y / g.tanh()
}

fn peak1(v: &mut [f32]) {
    let m = v.iter().fold(0f32, |m, x| m.max(x.abs())).max(1e-6);
    v.iter_mut().for_each(|x| *x /= m);
}

/// The cycle after each stage.
struct Cycles {
    one: [f32; N + 1],
    two: [f32; N + 1],
    bit: [f32; N + 1],
}
impl Cycles {
    /// What comes out in the end.
    fn out(&self, p: &FuzzParams) -> &[f32; N + 1] {
        if p.bit.value() {
            &self.bit
        } else if p.twice.value() {
            &self.two
        } else {
            &self.one
        }
    }
}

fn cycles(p: &FuzzParams) -> Cycles {
    let (db, ge) = (p.crunch.value(), p.diode.value() == Diode::Ge);
    let mut one = path(p, false).map(|u| clip(pluck(u), db, ge));
    peak1(&mut one);
    let mut two = path(p, true).map(|r| {
        let x = r.rem_euclid(1.) * N as f32;
        let k = (x as usize).min(N - 1);
        clip(one[k] + (one[k + 1] - one[k]) * (x - k as f32), db, ge)
    });
    peak1(&mut two);
    let src = if p.twice.value() { two } else { one };
    // About two holds a kHz per cycle of a low note.
    let steps = (p.bit_rate.value() * 2.).round().max(2.);
    let bit: [f32; N + 1] = std::array::from_fn(|i| {
        let u = ((i as f32 / N as f32) * steps).floor() / steps;
        if src[(u * N as f32) as usize] >= 0. { 1. } else { -1. }
    });
    Cycles { one, two, bit }
}

/// `n` cycles from `left` to `right` around `y`, `amp` up and down.
fn wave(v: &[f32; N + 1], n: usize, left: f32, right: f32, y: f32, amp: f32) -> Vec<Pos2> {
    let all = n * N;
    (0..=all).map(|i| pos2(left + (right - left) * i as f32 / all as f32, y - amp * v[i % N])).collect()
}

// ---------------------------------------------------------------- the top bar

const BAR_MID: f32 = 16.5;
/// The band's lower edge: the dry wave around this height, this far up and down.
const EDGE: (f32, f32) = (37.5, 5.5);
const PREV: Rect = Rect { min: pos2(264., 3.), max: pos2(284., 31.) };
const NEXT: Rect = Rect { min: pos2(398., 3.), max: pos2(418., 31.) };
const SAVE: Rect = Rect { min: pos2(432., 5.), max: pos2(459., 29.) };
const DICE: Rect = Rect { min: pos2(459., 5.), max: pos2(502., 29.) };
const BYPASS: Rect = Rect { min: pos2(522., 3.), max: pos2(586., 31.) };
/// The preset list and Save's box hang here.
const LIST: Rect = Rect { min: pos2(264., 0.), max: pos2(533., 46.) };
/// Words on the band: quiet ones, and BYPASS while it is off.
const QUIET: Color32 = Color32::from_rgb(168, 165, 157);
const DIM: Color32 = Color32::from_rgb(106, 104, 99);

/// The SpaceKidLabs logo (brand/logo.svg): the mark, SPACEKID, LABS. `at` = its left edge and middle.
fn spacekidlabs(ui: &Ui, at: Pos2, s: f32, ink: Color32) {
    let p = |x: f32, y: f32| pos2(at.x + (x - 16.) * s, at.y + (y - 40.) * s);
    let mark: Vec<Pos2> = (0..=240)
        .map(|i| {
            let t = TAU * i as f32 / 240.;
            p(40. + 24. * (3. * t).cos(), 40. + 24. * (2. * t).sin())
        })
        .collect();
    ui.painter().add(Shape::line(mark, Stroke::new(1.05, ink)));
    for (word, size, track, base) in [("SPACEKID", 32., 0.1, 41.92), ("LABS", 16., 1.15, 61.12)] {
        let pitch = size * (0.612 + track);
        for (i, c) in word.chars().enumerate() {
            let g = ui.painter().layout_no_wrap(c.to_string(), font("logo", size * s), ink);
            let baseline = g.rows.first().and_then(|r| r.glyphs.first()).map_or(0., |gl| gl.pos.y);
            ui.painter().galley(p(91.2 + pitch * i as f32, base) - vec2(0., baseline), g, ink);
        }
    }
}

/// The black band, down to the sound going in.
fn band(painter: &Painter, o: Pos2) {
    let edge = wave(&dry(), 9, o.x, o.x + LAYOUT_W, o.y + EDGE.0, EDGE.1);
    let mut m = Mesh::default();
    for (i, p) in edge.iter().enumerate() {
        m.colored_vertex(pos2(p.x, o.y), INK);
        m.colored_vertex(*p, INK);
        if i > 0 {
            let k = 2 * i as u32;
            m.add_triangle(k - 2, k - 1, k);
            m.add_triangle(k - 1, k, k + 1);
        }
    }
    painter.add(Shape::mesh(m));
    // The mesh's edge is hard; a thin line over it is smooth.
    painter.add(Shape::line(edge, Stroke::new(1.2, INK)));
}

/// `text` as large as fits in `room`, up to `size`; under 10 points it is cut.
fn fitted(painter: &Painter, text: &str, size: f32, room: f32) -> Arc<Galley> {
    let set = |t: &str, size: f32| painter.layout_no_wrap(t.to_string(), font("anton", size), PAPER);
    let full = set(text, size);
    if full.size().x <= room {
        return full;
    }
    let size = (size * room / full.size().x).max(10.);
    let mut keep: Vec<char> = text.chars().collect();
    let mut g = set(text, size);
    while g.size().x > room && keep.pop().is_some() {
        g = set(&format!("{}…", keep.iter().collect::<String>().trim_end()), size);
    }
    g
}

fn header(ui: &mut Ui, o: Pos2, setter: &ParamSetter, p: &FuzzParams, view: &mut View) {
    let painter = ui.painter().clone();
    let at = |r: Rect| r.translate(o.to_vec2());
    band(&painter, o);
    let title = painter.text(o + vec2(18., BAR_MID), Align2::LEFT_CENTER, "WEIRD FUZZ", font("anton", 19.2), PAPER);
    // A hairline, then the SpaceKidLabs logo, as in the other plugins.
    let x = title.right() + 8.;
    painter.line_segment([pos2(x, o.y + BAR_MID - 10.), pos2(x, o.y + BAR_MID + 10.)], Stroke::new(1., PAPER.gamma_multiply(0.45)));
    spacekidlabs(ui, pos2(x + 9., o.y + BAR_MID), 0.317, PAPER);

    let name = p.preset.read().map(|n| n.clone()).unwrap_or_default();
    let clean = name.trim_end_matches('*').to_string();
    let dirty = view.loaded.as_ref().is_some_and(|q| differs(q, &presets::capture(p)));
    let shown = if dirty { format!("{clean} *") } else { clean.clone() };
    let names: Vec<String> = FACTORY.iter().map(|q| q.name.to_string()).chain(view.library.entries.iter().map(|e| e.name.clone())).collect();
    let idx = names.iter().position(|n| *n == clean);

    // ‹ preset ›. The arrows stay where they are, so they can be clicked again and again.
    let mid = button(ui, at(Rect::from_min_max(PREV.right_top(), NEXT.left_bottom())), "preset");
    let name = fitted(&painter, &shown, 15., mid.rect.width() - 6.);
    painter.galley(pos2(mid.rect.center().x, o.y + BAR_MID) - name.size() / 2., name, PAPER);
    for (r, left) in [(PREV, true), (NEXT, false)] {
        let r = button(ui, at(r), ("step", left));
        let (c, d) = (pos2(r.rect.center().x, o.y + BAR_MID), if left { 1. } else { -1. });
        painter.add(Shape::line(vec![c + vec2(2.2 * d, -4.5), c + vec2(-2.2 * d, 0.), c + vec2(2.2 * d, 4.5)], Stroke::new(if r.hovered() { 3. } else { 2. }, HOT)));
        if r.clicked() {
            let i = match (idx, left) {
                (Some(i), true) => (i + names.len() - 1) % names.len(),
                (Some(i), false) => (i + 1) % names.len(),
                (None, _) => 0,
            };
            load(setter, p, view, i);
        }
    }
    let quiet = |r: Rect, text: &str| {
        let r = button(ui, at(r), text);
        painter.text(pos2(r.rect.center().x, o.y + BAR_MID), Align2::CENTER_CENTER, text, font("anton", 11.), if r.hovered() { PAPER } else { QUIET });
        r
    };
    let sr = quiet(SAVE, "SAVE");
    if quiet(DICE, "RANDOM").clicked() {
        random(setter, p, view);
    }

    // BYPASS: dim, red while on.
    let br = button(ui, at(BYPASS), "bypass");
    let on = p.bypass.value();
    painter.text(o + vec2(582., BAR_MID), Align2::RIGHT_CENTER, "BYPASS", font("anton", 19.2), if on { HOT } else if br.hovered() { QUIET } else { DIM });
    if br.clicked() {
        set(setter, &p.bypass, !on);
    }
    if mid.clicked() {
        view.library.refresh();
        view.popup = if matches!(view.popup, Popup::Menu) { Popup::None } else { Popup::Menu };
    }
    let blank = |clean: &str| if FACTORY.iter().any(|q| q.name == clean) { String::new() } else { clean.to_string() };
    if sr.clicked() {
        view.popup = if matches!(view.popup, Popup::Save(_)) { Popup::None } else { Popup::Save(blank(&clean)) };
    }

    let ctx = ui.ctx().clone();
    match &mut view.popup {
        Popup::None => {}
        Popup::Menu => {
            let (mut pick, mut save) = (None, false);
            let area = Area::new(Id::new("preset-menu")).order(Order::Foreground).fixed_pos(at(LIST).left_bottom()).show(&ctx, |ui| {
                sheet().show(ui, |ui| {
                    dress(ui);
                    ui.set_width(LIST.width() - 22.6);
                    ui.spacing_mut().item_spacing.y = 4.;
                    save = row(ui, "Save as...", HOT);
                    ui.separator();
                    ScrollArea::vertical().max_height(230.).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for (i, n) in names.iter().enumerate() {
                            if i == FACTORY.len() {
                                ui.separator();
                            }
                            if row(ui, n, if Some(i) == idx { HOT } else { INK }) {
                                pick = Some(i);
                            }
                        }
                    });
                });
            });
            if save {
                view.popup = Popup::Save(blank(&clean));
            } else if let Some(i) = pick {
                load(setter, p, view, i);
                view.popup = Popup::None;
            } else if area.response.clicked_elsewhere() && !mid.clicked() {
                view.popup = Popup::None;
            }
        }
        Popup::Save(text) => {
            let mut done = None;
            Area::new(Id::new("preset-save")).order(Order::Foreground).fixed_pos(at(LIST).left_bottom()).show(&ctx, |ui| {
                sheet().show(ui, |ui| {
                    dress(ui);
                    ui.set_width(LIST.width() - 22.6);
                    ui.add(TextEdit::singleline(text).hint_text("Name").desired_width(f32::INFINITY)).request_focus();
                    ui.horizontal(|ui| {
                        if ui.button("Save").clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                            done = Some(true);
                        }
                        if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                            done = Some(false);
                        }
                    });
                });
            });
            if let Some(save) = done {
                let q = presets::capture(p);
                if save {
                    if let Some(i) = view.library.save(text, &q) {
                        if let Ok(mut n) = p.preset.write() {
                            *n = view.library.entries[i].name.clone();
                        }
                        view.loaded = Some(q);
                    }
                }
                view.popup = Popup::None;
            }
        }
    }
}

fn sheet() -> Frame {
    Frame::NONE.fill(SHEET).stroke(Stroke::new(1.3, INK)).corner_radius(4).inner_margin(10.)
}

fn row(ui: &mut Ui, s: &str, col: Color32) -> bool {
    let r = ui.add(Label::new(RichText::new(s).size(13.).color(col)).sense(Sense::click()));
    if r.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    r.clicked()
}

/// Loads entry `i` of the menu (factory first, then the user's).
fn load(setter: &ParamSetter, p: &FuzzParams, view: &mut View, i: usize) {
    let (name, q) = if i < FACTORY.len() {
        (FACTORY[i].name.to_string(), FACTORY[i].clone())
    } else if let Some(e) = view.library.entries.get(i - FACTORY.len()) {
        (e.name.clone(), e.preset.clone())
    } else {
        return;
    };
    presets::apply(setter, p, &q);
    if let Ok(mut n) = p.preset.write() {
        *n = name;
    }
    view.loaded = Some(q);
}

/// RANDOM: every stage anew (MIX and BYPASS stay).
fn random(setter: &ParamSetter, p: &FuzzParams, view: &mut View) {
    let q = presets::random(&mut view.rng, p.mix.value());
    presets::apply(setter, p, &q);
    if let Ok(mut n) = p.preset.write() {
        *n = "Random".into();
    }
    view.loaded = Some(q);
}

// ---------------------------------------------------------------- window size

pub fn zoom_for(window_width: u32) -> f32 {
    (window_width as f32).clamp(MIN_WIDTH, MAX_WIDTH) / LAYOUT_W
}

pub fn window_size_for(width: f32) -> (u32, u32) {
    let width = width.clamp(MIN_WIDTH, MAX_WIDTH);
    (width.round() as u32, (width * LAYOUT_H / LAYOUT_W).round() as u32)
}

/// A grip in the bottom-right corner. Dragging shows the new size; letting go asks the host.
fn resize_corner(ctx: &Context, state: &EguiState) {
    let size = 14.;
    let screen = ctx.screen_rect();
    let corner = Rect::from_min_size(screen.max - vec2(size, size), vec2(size, size));
    let zoom = ctx.pixels_per_point() / ctx.native_pixels_per_point().unwrap_or(1.);
    Area::new(Id::new("resize_corner")).order(Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
        let response = ui.interact(corner, Id::new("resize_grip"), Sense::drag());
        let grab = Id::new("resize_grab");
        let mut wanted = None;
        if let Some(pointer) = response.interact_pointer_pos() {
            let pixels = pointer.x * zoom;
            if response.drag_started() {
                let offset = state.size().0 as f32 - pixels;
                ctx.data_mut(|d| d.insert_temp(grab, offset));
            }
            let offset = ctx.data(|d| d.get_temp::<f32>(grab)).unwrap_or_default();
            wanted = Some(window_size_for(pixels + offset));
        }
        let painter = ui.painter();
        if let Some((w, h)) = wanted.filter(|_| response.dragged()) {
            let outline = Rect::from_min_size(screen.min, vec2(w as f32, h as f32) / zoom);
            painter.rect_stroke(outline.shrink(1.), 0, Stroke::new(2., HOT), StrokeKind::Inside);
            let label = format!("{w} × {h}  ·  {:.0}%", zoom_for(w) * 100.);
            let at = outline.max.min(screen.max) - vec2(28., 28.);
            let text = painter.layout_no_wrap(label, mono(11.), INK);
            let back = Rect::from_min_size(at - text.size(), text.size()).expand(6.);
            painter.rect_filled(back, 4, SHEET);
            painter.rect_stroke(back, 4, Stroke::new(1.5, INK), StrokeKind::Inside);
            painter.galley(back.min + vec2(6., 6.), text, INK);
        }
        if response.drag_stopped() {
            if let Some(wanted) = wanted.filter(|&w| w != state.size()) {
                state.set_requested_size(wanted);
            }
        }
        if response.hovered() || response.dragged() {
            ctx.set_cursor_icon(CursorIcon::ResizeNwSe);
        }
        let color = if response.hovered() || response.dragged() { HOT } else { SUB };
        for i in 1..=3 {
            let d = i as f32 * 3.;
            painter.line_segment([corner.max - vec2(d + 3., 3.), corner.max - vec2(3., d + 3.)], Stroke::new(1.2, color));
        }
    });
}

/// Clicks and drags the window with a made-up mouse, and checks what the host is told.
#[cfg(test)]
mod tests {
    use super::*;
    use nih_plug::prelude::{GuiContext, ParamPtr, PluginApi, PluginState};
    use std::sync::Mutex;

    #[derive(Default)]
    struct Host(Mutex<Vec<(char, String, f32)>>);
    impl GuiContext for Host {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        fn request_resize(&self) -> bool {
            true
        }
        unsafe fn raw_begin_set_parameter(&self, p: ParamPtr) {
            self.0.lock().unwrap().push(('b', p.name().into(), 0.));
        }
        unsafe fn raw_set_parameter_normalized(&self, p: ParamPtr, v: f32) {
            self.0.lock().unwrap().push(('s', p.name().into(), p.preview_plain(v)));
        }
        unsafe fn raw_end_set_parameter(&self, p: ParamPtr) {
            self.0.lock().unwrap().push(('e', p.name().into(), 0.));
        }
        fn get_state(&self) -> PluginState {
            unimplemented!()
        }
        fn set_state(&self, _: PluginState) {}
    }

    struct Rig {
        ctx: Context,
        host: Host,
        p: FuzzParams,
        view: View,
        t: f64,
    }
    impl Rig {
        fn new() -> Self {
            let p = FuzzParams::default();
            let view = View { library: Library::at(std::env::temp_dir().join("weird-fuzz-no-presets")), popup: Popup::None, loaded: Some(presets::capture(&p)), rng: Rng::new(1), words: Default::default(), width: None };
            let mut r = Self { ctx: Context::default(), host: Host::default(), p, view, t: 0. };
            opened(&r.ctx, &mut r.view);
            r.frame(vec![]);
            r.frame(vec![]);
            r
        }
        fn frame(&mut self, events: Vec<Event>) -> FullOutput {
            self.t += 0.4;
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(LAYOUT_W, LAYOUT_H))), time: Some(self.t), events, ..Default::default() };
            let (host, p, view) = (&self.host, &self.p, &mut self.view);
            self.ctx.run(input, |ctx| window_contents(ctx, &ParamSetter::new(host), p, view))
        }
        /// The names of the pictures this window has. Each one it draws must be one of them.
        fn pictures(&mut self) -> Vec<String> {
            let out = self.frame(vec![]);
            let have = self.ctx.tex_manager().read().allocated().map(|(id, m)| (*id, m.name.clone())).collect::<std::collections::HashMap<_, _>>();
            for shape in self.ctx.tessellate(out.shapes, out.pixels_per_point) {
                if let epaint::Primitive::Mesh(m) = shape.primitive {
                    assert!(have.contains_key(&m.texture_id), "draws {:?}, which this window doesn't have", m.texture_id);
                }
            }
            let mut names: Vec<String> = have.into_values().collect();
            names.sort();
            names
        }
        fn mouse(&mut self, pts: &[(f32, f32)]) -> Vec<(char, String, f32)> {
            let press = |at: (f32, f32), pressed| Event::PointerButton { pos: pos2(at.0, at.1), button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            self.host.0.lock().unwrap().clear();
            self.frame(vec![Event::PointerMoved(pos2(pts[0].0, pts[0].1))]);
            self.frame(vec![press(pts[0], true)]);
            for q in &pts[1..] {
                self.frame(vec![Event::PointerMoved(pos2(q.0, q.1))]);
            }
            self.frame(vec![press(*pts.last().unwrap(), false)]);
            self.frame(vec![]);
            let edits = std::mem::take(&mut *self.host.0.lock().unwrap());
            let count = |k| edits.iter().filter(|e| e.0 == k).count();
            assert_eq!(count('b'), count('e'), "{edits:?}");
            edits
        }
    }
    fn last(e: &[(char, String, f32)], name: &str) -> f32 {
        e.iter().rev().find(|x| x.0 == 's' && x.1 == name).unwrap_or_else(|| panic!("no {name} in {e:?}")).2
    }

    #[test]
    fn the_top_bar_answers_the_mouse() {
        let mut r = Rig::new();
        let mid = |r: Rect| (r.center().x, r.center().y);
        assert_eq!(last(&r.mouse(&[mid(BYPASS)]), "Bypass"), 1.);
        r.mouse(&[mid(NEXT)]);
        assert_eq!(*r.p.preset.read().unwrap(), "Tight Late");
        r.mouse(&[mid(PREV)]);
        assert_eq!(*r.p.preset.read().unwrap(), "Tight Early");
        assert!(r.mouse(&[(340., 16.)]).is_empty() && matches!(r.view.popup, Popup::Menu));
        assert!(r.mouse(&[mid(SAVE)]).is_empty() && matches!(r.view.popup, Popup::Save(_)));
        r.view.popup = Popup::None;
        // RANDOM turns every stage, and leaves MIX and BYPASS.
        let e = r.mouse(&[mid(DICE)]);
        assert_eq!(*r.p.preset.read().unwrap(), "Random");
        assert!(last(&e, "Crunch") >= 5. && last(&e, "Mix") == 100. && !e.iter().any(|x| x.1 == "Bypass"), "{e:?}");
    }

    /// Closed and opened again (0.0.6 came back without its words).
    #[test]
    fn opened_again_it_has_all_its_pictures() {
        let mut r = Rig::new();
        let first = r.pictures();
        assert!(first.len() > 1, "{first:?}");
        r.ctx = Context::default();
        opened(&r.ctx, &mut r.view);
        r.frame(vec![]);
        assert_eq!(r.pictures(), first);
    }

    #[test]
    fn words_answer_the_mouse() {
        let mut r = Rig::new();
        let at = |m: Mode, i: usize, x: f32| {
            let w = words::places(m)[i];
            (w.left() + w.width() * x, w.center().y)
        };
        // SPOT: sideways = where, up and down = how tight. Grabbed by its line, it doesn't jump.
        let (a, b) = (at(Mode::Spot, 0, 0.3), at(Mode::Spot, 0, 0.5));
        let e = r.mouse(&[a, (a.0 + 20., a.1), (b.0, b.1 + 60.)]);
        assert!((last(&e, "Spot") - 50.).abs() < 1. && last(&e, "Tight") < 75., "{e:?}");
        // RESTART and BACK, by name; the line is where the cycle starts again or turns.
        assert_eq!(last(&r.mouse(&[words::mode_at(1).center().into()]), "Mode"), 1.);
        r.p.mode = EnumParam::new("Mode", Mode::Restart);
        let (a, b) = (at(Mode::Restart, 0, 0.3), at(Mode::Restart, 0, 0.5));
        let e = r.mouse(&[a, (a.0 + 20., a.1), b]);
        assert!((last(&e, "Restart Speed") - 2.).abs() < 0.05 && !e.iter().any(|x| x.1 == "Spot"), "{e:?}");
        assert_eq!(last(&r.mouse(&[words::mode_at(2).center().into()]), "Mode"), 2.);
        r.p.mode = EnumParam::new("Mode", Mode::Back);
        let (a, b) = (at(Mode::Back, 0, 0.2), at(Mode::Back, 0, 0.4));
        assert!((last(&r.mouse(&[a, (a.0 + 20., a.1), b]), "Back Turn") - 40.).abs() < 1.);
        assert_eq!(last(&r.mouse(&[words::mode_at(0).center().into()]), "Mode"), 0.);
        r.p.mode = EnumParam::new("Mode", Mode::Spot);
        // CRUNCH, the diode, ×2, 1-BIT (a click switches it, a drag sets the rate and switches it on), ORDER, MIX.
        assert!((last(&r.mouse(&[at(Mode::Spot, 1, 0.9)]), "Crunch") - 18.).abs() < 0.3);
        assert_eq!(last(&r.mouse(&[words::diode_at(Mode::Spot, 1).center().into()]), "Diode"), 1.);
        assert_eq!(last(&r.mouse(&[at(Mode::Spot, 2, 0.5)]), "Twice"), 1.);
        assert_eq!(last(&r.mouse(&[at(Mode::Spot, 3, 0.5)]), "1-Bit"), 1.);
        let e = r.mouse(&[at(Mode::Spot, 3, 0.2), at(Mode::Spot, 3, 0.5), at(Mode::Spot, 3, 1.)]);
        assert!(last(&e, "1-Bit Rate") > 15.5 && last(&e, "1-Bit") == 1., "{e:?}");
        assert!((last(&r.mouse(&[at(Mode::Spot, 4, 0.5)]), "Order") - 50.).abs() < 1.);
        assert!((last(&r.mouse(&[at(Mode::Spot, 5, 0.25)]), "Mix") - 25.).abs() < 1.);
    }

    #[test]
    fn the_winding_rises_once_through_the_cycle() {
        for (spot, tight) in [(0.05, 0.97), (0.8, 0.97), (0.5, 0.), (0.2, 0.5)] {
            let w = winding(spot, tight);
            assert!(w[0].abs() < 1e-6 && (w[N] - 1.).abs() < 1e-3, "{spot} {tight}: {}", w[N]);
            assert!(w.windows(2).all(|p| p[1] >= p[0] - 1e-4));
        }
    }
}

//! WORDS: the window is six words, and each stage does to its own word what it does to the sound. SPOT is read
//! slowly far from the red line and fast near it, RESTART starts again, BACK turns round, CRUNCH is driven into
//! a ceiling and a floor, ×2 is printed twice, 1-BIT is made of blocks. A word is filled as far as it is
//! turned up; the red line is its handle. Underneath: the sound that comes out.
//!
//! The words are drawn here, pixel by pixel, whenever something changes, and kept as textures.

use super::*;
use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use std::collections::HashMap;
use std::sync::OnceLock;

/// The pale words are black, thinly: a light colour gets a white edge, because the graphics card brightens a
/// texture's half-covered pixels. Black stays black.
const PALE: Color32 = Color32::from_black_alpha(32);
const PALE_HOT: Color32 = Color32::from_black_alpha(62);
const LEFT: f32 = 18.;
const RIGHT: f32 = 582.;
const GAP: f32 = 18.;
const NAMES_Y: f32 = 54.;

/// One word as ink, 0..1 a pixel, cut to the ink's own edges.
#[derive(Clone)]
struct Mask {
    w: usize,
    h: usize,
    a: Vec<f32>,
}

fn anton() -> &'static FontRef<'static> {
    static FONT: OnceLock<FontRef<'static>> = OnceLock::new();
    FONT.get_or_init(|| FontRef::try_from_slice(ANTON).expect("Anton is built in"))
}

/// The ink's box in font units (left, top, width, height), y down.
fn ink_box(text: &str) -> (f32, f32, f32, f32) {
    let f = anton();
    let (mut x, mut before) = (0., None);
    let (mut l, mut t, mut r, mut b) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for c in text.chars() {
        let id = f.glyph_id(c);
        x += before.map_or(0., |p| f.kern_unscaled(p, id));
        if let Some(o) = f.outline(id) {
            let (y0, y1) = (o.bounds.min.y.max(o.bounds.max.y), o.bounds.min.y.min(o.bounds.max.y));
            (l, r) = (l.min(x + o.bounds.min.x), r.max(x + o.bounds.max.x));
            (t, b) = (t.min(-y0), b.max(-y1));
        }
        x += f.h_advance_unscaled(id);
        before = Some(id);
    }
    (l, t, r - l, b - t)
}

/// A word's width for a height of 1.
fn aspect(text: &str) -> f32 {
    let (_, _, w, h) = ink_box(text);
    w / h
}

impl Mask {
    /// A word `h` pixels high.
    fn word(text: &str, h: usize) -> Self {
        let f = anton();
        let (l, t, bw, bh) = ink_box(text);
        let k = h as f32 / bh;
        let w = (bw * k).ceil().max(1.) as usize;
        let mut m = Self { w, h, a: vec![0.; w * h] };
        let scaled = f.as_scaled(PxScale::from(k * f.height_unscaled()));
        let (mut x, mut before) = (-l * k, None);
        for c in text.chars() {
            let id = f.glyph_id(c);
            x += before.map_or(0., |p| scaled.kern(p, id));
            if let Some(o) = f.outline_glyph(id.with_scale_and_position(scaled.scale(), point(x, -t * k))) {
                let b = o.px_bounds();
                o.draw(|gx, gy, v| {
                    let (px, py) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                    if (0..w as i32).contains(&px) && (0..h as i32).contains(&py) {
                        let a = &mut m.a[py as usize * w + px as usize];
                        *a = a.max(v.min(1.));
                    }
                });
            }
            x += scaled.h_advance(id);
            before = Some(id);
        }
        m
    }

    /// The word read along, as the sound is: place `u` shows what `read(u)` says (0..1).
    fn read(&self, read: impl Fn(f32) -> f32) -> Self {
        let (w, wf) = (self.w, self.w as f32);
        // What each new column covers of the old ones, at least a pixel.
        let spans: Vec<(f32, f32)> = (0..w)
            .map(|i| {
                let (a, b) = (read(i as f32 / wf) * wf, read((i as f32 + 0.999) / wf) * wf);
                let (a, b) = if (a - b).abs() > wf / 2. { (a, a) } else { (a.min(b), a.max(b)) };
                let (mid, half) = ((a + b) / 2., ((b - a) / 2.).max(0.5));
                ((mid - half).clamp(0., wf - 1.), (mid + half).clamp(1., wf))
            })
            .collect();
        let mut out = Self { w, h: self.h, a: vec![0.; w * self.h] };
        let mut sum = vec![0.; w + 1];
        for y in 0..self.h {
            let row = &self.a[y * w..(y + 1) * w];
            for i in 0..w {
                sum[i + 1] = sum[i] + row[i];
            }
            let upto = |x: f32| {
                let i = (x as usize).min(w - 1);
                sum[i] + row[i] * (x - i as f32)
            };
            for (i, &(a, b)) in spans.iter().enumerate() {
                out.a[y * w + i] = (upto(b) - upto(a)) / (b - a).max(1e-3);
            }
        }
        out
    }

    /// Driven into the top and the bottom, `drive` 0..1.
    fn squash(&self, drive: f32) -> Self {
        let (d, h) = (0.15 + 1.95 * drive, self.h);
        let mut out = self.clone();
        for y in 0..h {
            let v = (2. * (y as f32 + 0.5) / h as f32 - 1.) * d.tanh();
            let from = ((v.atanh() / d + 1.) / 2. * h as f32 - 0.5).clamp(0., h as f32 - 1.);
            let (i, f) = (from as usize, from.fract());
            let j = (i + 1).min(h - 1);
            for x in 0..self.w {
                out.a[y * self.w + x] = self.a[i * self.w + x] * (1. - f) + self.a[j * self.w + x] * f;
            }
        }
        out
    }

    /// Blocks, each all ink or none, `rows` from top to bottom.
    fn blocks(&self, rows: f32) -> Self {
        let g = self.h as f32 / rows;
        let cell = |i: usize| (i as f32 / g) as usize;
        let (cols, rows) = (cell(self.w - 1) + 1, cell(self.h - 1) + 1);
        let (mut sum, mut n) = (vec![0.; cols * rows], vec![0.; cols * rows]);
        for (i, a) in self.a.iter().enumerate() {
            let c = cell(i / self.w) * cols + cell(i % self.w);
            sum[c] += a;
            n[c] += 1.;
        }
        let mut out = self.clone();
        for (i, a) in out.a.iter_mut().enumerate() {
            let c = cell(i / self.w) * cols + cell(i % self.w);
            *a = if sum[c] > n[c] * 0.5 { 1. } else { 0. };
        }
        out
    }

    fn image(&self) -> ColorImage {
        let pixels = self.a.iter().map(|a| Color32::from_white_alpha((a * 255.).round() as u8)).collect();
        ColorImage { size: [self.w, self.h], pixels }
    }
}

/// The words as last drawn, with what they were drawn for.
#[derive(Default)]
pub(super) struct Cache(HashMap<&'static str, ([u32; 4], Mask, TextureHandle)>);
impl Cache {
    /// The word's texture and its size in points, to be drawn pixel for pixel.
    fn get(&mut self, ui: &Ui, text: &'static str, h: f32, key: [f32; 3], change: impl Fn(&Mask) -> Mask) -> (TextureId, Vec2) {
        let ppp = ui.ctx().pixels_per_point();
        let px = ((h * ppp).round() as usize).clamp(8, 1200);
        let size = |m: &Mask| vec2(m.w as f32, m.h as f32) / ppp;
        let key = [px as u32, key[0].to_bits(), key[1].to_bits(), key[2].to_bits()];
        match self.0.get_mut(text) {
            Some((k, mask, tex)) if *k == key => return (tex.id(), size(mask)),
            Some((k, mask, tex)) if k[0] == key[0] => {
                tex.set(change(mask).image(), TextureOptions::NEAREST);
                *k = key;
                return (tex.id(), size(mask));
            }
            _ => {}
        }
        let mask = Mask::word(text, px);
        let tex = ui.ctx().load_texture(text, change(&mask).image(), TextureOptions::NEAREST);
        let got = (tex.id(), size(&mask));
        self.0.insert(text, (key, mask, tex));
        got
    }
}

/// A row of words, one height, from edge to edge.
fn row<const K: usize>(words: [&str; K], tallest: f32, y: f32) -> [Rect; K] {
    let ws = words.map(aspect);
    let sum: f32 = ws.iter().sum();
    let room = RIGHT - LEFT;
    let h = tallest.min((room - GAP * (K - 1) as f32) / sum);
    let gap = (room - h * sum) / (K - 1) as f32;
    let mut x = LEFT;
    ws.map(|w| {
        let r = Rect::from_min_size(pos2(x, y + (tallest - h) / 2.), vec2(w * h, h));
        x += w * h + gap;
        r
    })
}

/// Where the six words are: the first stage, CRUNCH, ×2, 1-BIT, ORDER, MIX.
pub(super) fn places(mode: Mode) -> [Rect; 6] {
    static ALL: OnceLock<[[Rect; 6]; 3]> = OnceLock::new();
    ALL.get_or_init(|| {
        let [c, d, e, f] = row(["×2", "1-BIT", "ORDER", "MIX"], 66., 218.);
        MODES.map(|(_, name)| {
            let [a, b] = row([name, "CRUNCH"], 112., 72.);
            [a, b, c, d, e, f]
        })
    })[mode as usize]
}

pub(super) fn mode_at(i: usize) -> Rect {
    let (x, w) = [(18., 26.), (56., 42.), (110., 28.)][i];
    Rect::from_min_size(pos2(x - 5., NAMES_Y - 8.), vec2(w + 10., 16.))
}
pub(super) fn diode_at(mode: Mode, i: usize) -> Rect {
    Rect::from_min_size(pos2(places(mode)[1].left() - 5. + 26. * i as f32, NAMES_Y - 8.), vec2(24., 16.))
}

fn draw(ui: &Ui, (tex, size): (TextureId, Vec2), r: Rect, from: f32, to: f32, col: Color32) {
    if to > from {
        let r = Rect::from_min_size(r.min, size);
        let part = Rect::from_min_max(pos2(r.left() + r.width() * from, r.top()), pos2(r.left() + r.width() * to, r.bottom()));
        ui.painter().image(tex, part, Rect::from_min_max(pos2(from, 0.), pos2(to, 1.)), col);
    }
}
/// Ink as far as it is turned up, then pale.
fn filled(ui: &Ui, tex: (TextureId, Vec2), r: Rect, v: f32) {
    draw(ui, tex, r, 0., v, INK);
    draw(ui, tex, r, v, 1., PALE);
}
fn needle(ui: &Ui, r: Rect, v: f32, out: f32, resp: &Response) {
    let x = r.left() + r.width() * v;
    let hot = resp.hovered() || resp.dragged();
    ui.painter().line_segment([pos2(x, r.top() - out), pos2(x, r.bottom() + out)], Stroke::new(2.4, HOT));
    ui.painter().circle_filled(pos2(x, r.top() - out), if hot { 6.5 } else { 4.8 }, HOT);
}

pub(super) fn show(ui: &mut Ui, o: Pos2, setter: &ParamSetter, p: &FuzzParams, cache: &mut Cache) {
    let mode = p.mode.value();
    // On whole pixels, so the letters stay sharp.
    let ppp = ui.ctx().pixels_per_point();
    let r = places(mode).map(|r| {
        let at = o + r.min.to_vec2();
        Rect::from_min_size(pos2((at.x * ppp).round() / ppp, (at.y * ppp).round() / ppp), r.size())
    });
    let grab = |r: Rect| r.expand2(vec2(7., 9.));
    let painter = ui.painter().clone();
    let small = |x: f32, y: f32, s: String| {
        painter.text(pos2(x, o.y + y), Align2::LEFT_CENTER, s, mono(10.5), SUB);
    };

    // The first stage.
    let (param, along) = first(p);
    let resp = fader(ui, setter, param, r[0], grab(r[0]), along, false);
    if mode == Mode::Spot {
        tight(ui, setter, p, &resp);
    }
    let resp = if mode == Mode::Spot { resp.on_hover_cursor(CursorIcon::Grab) } else { resp };
    let (w, at) = (path(p, false), along.place(param));
    let key = match mode {
        Mode::Spot => [p.spot.value(), p.tight.value(), 0.],
        _ => [param.value(), 0., 0.],
    };
    let speed = p.speed.value();
    let tex = cache.get(ui, MODES[mode as usize].1, r[0].height(), key, |m| {
        m.read(|u| match mode {
            Mode::Restart => (u * speed).fract(),
            _ => {
                let x = u * N as f32;
                let i = (x as usize).min(N - 1);
                let v = w[i] + (w[i + 1] - w[i]) * (x - i as f32);
                // SPOT half as far as the sound goes, so the word can still be read.
                if mode == Mode::Spot { 0.5 * (v + u) } else { v }
            }
        })
    });
    draw(ui, tex, r[0], 0., 1., INK);
    needle(ui, r[0], at, 7., &resp);
    small(r[0].left(), 200., match mode {
        Mode::Spot => format!("spot {:.0} % · tight {:.0} %", p.spot.value(), p.tight.value()),
        Mode::Restart => format!("speed {speed:.2}×"),
        Mode::Back => format!("turn {:.0} %", p.turn.value()),
    });
    for (i, (m, name)) in MODES.into_iter().enumerate() {
        let b = button(ui, mode_at(i).translate(o.to_vec2()), ("mode", i));
        painter.text(b.rect.left_center() + vec2(5., 0.), Align2::LEFT_CENTER, name, font("anton", 12.5), if m == mode { HOT } else if b.hovered() { INK } else { SUB });
        if b.clicked() && m != mode {
            set(setter, &p.mode, m);
        }
    }

    // CRUNCH.
    let resp = fader(ui, setter, &p.crunch, r[1], grab(r[1]), Along::Range, true);
    let v = Along::Range.place(&p.crunch);
    let tex = cache.get(ui, "CRUNCH", r[1].height(), [v, 0., 0.], |m| m.squash(v));
    filled(ui, tex, r[1], v);
    needle(ui, r[1], v, 7., &resp);
    small(r[1].left(), 200., crunch_text(p));
    for (i, (d, name)) in [(Diode::Si, "Si"), (Diode::Ge, "Ge")].into_iter().enumerate() {
        let b = button(ui, diode_at(mode, i).translate(o.to_vec2()), ("diode", i));
        let on = p.diode.value() == d;
        painter.text(b.rect.left_center() + vec2(5., 0.), Align2::LEFT_CENTER, name, font("anton", 12.5), if on { HOT } else if b.hovered() { INK } else { SUB });
        if b.clicked() && !on {
            set(setter, &p.diode, d);
        }
    }

    // ×2: printed twice.
    let b = button(ui, grab(r[2]), "twice");
    let on = p.twice.value();
    let tex = cache.get(ui, "×2", r[2].height(), [0.; 3], Mask::clone);
    if on {
        draw(ui, tex, r[2].translate(Vec2::splat((4. * ppp).round() / ppp)), 0., 1., HOT);
    }
    draw(ui, tex, r[2], 0., 1., if on { INK } else if b.hovered() { PALE_HOT } else { PALE });
    small(r[2].left(), 300., if on { "on" } else { "off" }.into());
    if b.clicked() {
        set(setter, &p.twice, !on);
    }

    // 1-BIT: a click switches it; a drag sets the rate, and switches it on.
    let resp = fader(ui, setter, &p.bit_rate, r[3], grab(r[3]), Along::Range, false);
    let (on, rate) = (p.bit.value(), p.bit_rate.value());
    if resp.clicked() || (resp.drag_started() && !on) {
        set(setter, &p.bit, !on);
    }
    let tex = cache.get(ui, "1-BIT", r[3].height(), [if on { rate } else { 0. }, 0., 0.], |m| if on { m.blocks(6. + 2. * rate) } else { m.clone() });
    draw(ui, tex, r[3], 0., 1., if on { INK } else if resp.hovered() { PALE_HOT } else { PALE });
    if on {
        needle(ui, r[3], Along::Range.place(&p.bit_rate), 5., &resp);
    }
    small(r[3].left(), 300., if on { format!("{rate:.1} kHz") } else { "off".into() });

    for (i, (param, name)) in [(&p.order, "ORDER"), (&p.mix, "MIX")].into_iter().enumerate() {
        let r = r[4 + i];
        let resp = fader(ui, setter, param, r, grab(r), Along::Range, true);
        let v = param.value() / 100.;
        let tex = cache.get(ui, name, r.height(), [0.; 3], Mask::clone);
        filled(ui, tex, r, v);
        needle(ui, r, v, 5., &resp);
        small(r.left(), 300., format!("{:.0} %", param.value()));
    }

    // What comes out: while bypassed, the sound that went in.
    let c = cycles(p);
    let out = if p.bypass.value() { &dry() } else { c.out(p) };
    painter.add(Shape::line(wave(out, 9, o.x, o.x + LAYOUT_W, o.y + 332., 14.), Stroke::new(1.8, HOT)));
}

/// SPOT's other direction: up = tighter.
fn tight(ui: &Ui, setter: &ParamSetter, p: &FuzzParams, resp: &Response) {
    let id = resp.id.with("tight");
    if resp.drag_started() {
        setter.begin_set_parameter(&p.tight);
        let from = ui.input(|i| i.pointer.press_origin()).unwrap_or(resp.rect.center()).y;
        ui.data_mut(|d| d.insert_temp(id, (p.tight.value(), from)));
    }
    if resp.dragged() || resp.drag_stopped() {
        if let (Some((v, last)), Some(pos)) = (ui.data(|d| d.get_temp::<(f32, f32)>(id)), resp.interact_pointer_pos()) {
            let v = v + (last - pos.y) * if ui.input(|i| i.modifiers.shift) { 0.09 } else { 0.6 };
            setter.set_parameter(&p.tight, v.clamp(0., 100.));
            ui.data_mut(|d| d.insert_temp(id, (v, pos.y)));
        }
    }
    if resp.drag_stopped() {
        setter.end_set_parameter(&p.tight);
        ui.data_mut(|d| d.remove::<(f32, f32)>(id));
    }
    if resp.double_clicked() {
        set(setter, &p.tight, p.tight.default_plain_value());
    }
}

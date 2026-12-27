//! Farben, Schriften, Verläufe und eigene Bedienelemente.
use eframe::egui::style::StyleModifier;
use eframe::egui::*;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    pub bg: Color32, pub panel: Color32, pub input: Color32, pub line: Color32, pub text: Color32, pub muted: Color32, pub accent: Color32,
    pub selected: Color32, pub warn: Color32, pub thumb: Color32, pub on: Color32, pub on_text: Color32,
}

pub const fn rgb(h: u32) -> Color32 { Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8) }

const fn palette(c: [u32; 12]) -> Palette {
    Palette {
        bg: rgb(c[0]), panel: rgb(c[1]), input: rgb(c[2]), line: rgb(c[3]), text: rgb(c[4]), muted: rgb(c[5]), accent: rgb(c[6]),
        selected: rgb(c[7]), warn: rgb(c[8]), thumb: rgb(c[9]), on: rgb(c[10]), on_text: rgb(c[11]),
    }
}
pub const LIGHT: Palette = palette([0xD9D5CE, 0xF1EEE8, 0xF1EEE8, 0xBDB6AC, 0x1A1618, 0x5A5256, 0xC22A6B, 0xE6C9D8, 0x96290F, 0x8D858A, 0x1A1618, 0xF6F2EE]);
pub const DARK: Palette = palette([0x000000, 0x141315, 0x1E1C1F, 0x383439, 0xF6F2EE, 0xA69FA6, 0xEC5C9C, 0x4A2036, 0xF0A083, 0x5C555D, 0xF6F2EE, 0x1A1618]);
/// Das Bearbeiten-Feld ist in beiden Modi fliederfarben und hat deshalb eigene Farben.
pub const LILAC: Palette = palette([0xD9B3CF, 0xF5E8F0, 0xEFDBE8, 0xB58BAA, 0x1D1119, 0x4A2F41, 0xA01F5C, 0xDDB8D1, 0x7A1414, 0x94668A, 0x1D1119, 0xFFFFFF]);
pub const PINK: Color32 = rgb(0xE0397F);

pub fn sans(size: f32) -> FontId { FontId::proportional(size) }
pub fn bold(size: f32) -> FontId { FontId::new(size, FontFamily::Name("bold".into())) }
pub fn serif(size: f32) -> FontId { FontId::new(size, FontFamily::Name("serif".into())) }
pub fn italic(size: f32) -> FontId { FontId::new(size, FontFamily::Name("italic".into())) }

/// Schriften aus Windows laden; fehlt eine, gilt die nächste passende.
pub fn load_fonts(ctx: &Context) {
    let mut f = FontDefinitions::default();
    let dir = std::env::var("WINDIR").unwrap_or(r"C:\Windows".into()) + r"\Fonts\";
    let mut add = |name: &str, files: &[(&str, bool)]| {
        for (file, sitka) in files {
            let Ok(data) = std::fs::read(format!("{dir}{file}")) else { continue };
            let mut font = FontData::from_owned(data);
            // Sitka ist für große Überschriften feiner gezeichnet ("Sitka Display").
            if *sitka { font.tweak.coords.push(b"opsz", 23.0); }
            f.font_data.insert(name.into(), Arc::new(font));
            return true;
        }
        false
    };
    let sans = add("segoe", &[("segoeui.ttf", false)]);
    let bold = add("segoe-bold", &[("seguisb.ttf", false), ("segoeuib.ttf", false)]);
    let serif = add("sitka", &[("SitkaVF.ttf", true), ("constan.ttf", false), ("georgia.ttf", false)]);
    let italic = add("sitka-italic", &[("SitkaVF-Italic.ttf", true), ("constani.ttf", false), ("georgiai.ttf", false)]);
    let symbols = add("symbols", &[("seguisym.ttf", false)]);

    let mut base = f.families[&FontFamily::Proportional].clone();
    if symbols { base.insert(0, "symbols".into()); }
    if sans { base.insert(0, "segoe".into()); }
    for (family, font, found) in [("bold", "segoe-bold", bold), ("serif", "sitka", serif), ("italic", "sitka-italic", italic)] {
        let mut list = base.clone();
        if found { list.insert(0, font.into()); }
        f.families.insert(FontFamily::Name(family.into()), list);
    }
    f.families.insert(FontFamily::Proportional, base);
    ctx.set_fonts(f);
}

/// Die eingebauten Bedienelemente von egui an das Design anpassen.
pub fn style(s: &mut Style, p: Palette) {
    s.spacing.item_spacing = vec2(0.0, 0.0);
    s.spacing.button_padding = vec2(15.0, 6.0);
    s.spacing.interact_size.y = 38.0;
    s.spacing.scroll = style::ScrollStyle::floating();
    for (id, size) in [(TextStyle::Body, 14.0), (TextStyle::Button, 14.0), (TextStyle::Small, 12.5)] { s.text_styles.insert(id, sans(size)); }
    s.interaction.selectable_labels = false;
    let v = &mut s.visuals;
    v.override_text_color = Some(p.text);
    v.panel_fill = p.bg;
    v.window_fill = p.panel;
    v.window_stroke = Stroke::new(1.0, p.line);
    v.window_corner_radius = 28.into();
    v.menu_corner_radius = 16.into();
    v.extreme_bg_color = p.input;
    v.selection.bg_fill = p.selected;
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.warn_fg_color = p.warn;
    for (w, fill, stroke) in [
        (&mut v.widgets.noninteractive, p.panel, p.line), (&mut v.widgets.inactive, p.input, p.line), (&mut v.widgets.hovered, p.input, p.accent),
        (&mut v.widgets.active, p.input, p.accent), (&mut v.widgets.open, p.input, p.accent),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0, stroke);
        w.fg_stroke = Stroke::new(1.5, p.text);
        w.corner_radius = 19.into();
        w.expansion = 0.0;
    }
}

pub fn apply(ctx: &Context, p: Palette) {
    ctx.all_styles_mut(|s| style(s, p));
    let theme = if p == LIGHT { SystemTheme::Light } else { SystemTheme::Dark };
    ctx.send_viewport_cmd(ViewportCommand::SetTheme(theme)); // Titelleiste von Windows
}

// -------------------------------------------------------------- Verläufe

/// Farbverläufe als kleine Texturen, die beim Zeichnen gestreckt werden.
pub struct Gradients { pub tiles: Vec<TextureHandle>, pub stage: TextureHandle, pub lilac: TextureHandle }

type Stops = &'static [(f32, u32)];

fn color_at(stops: Stops, t: f32) -> Color32 {
    let next = stops.iter().position(|s| s.0 >= t);
    let (a, b) = match next { Some(0) => return rgb(stops[0].1), None => return rgb(stops[stops.len() - 1].1), Some(i) => (stops[i - 1], stops[i]) };
    let k = (t - a.0) / (b.0 - a.0);
    let (x, y) = (rgb(a.1), rgb(b.1));
    let mix = |i: usize| (x[i] as f32 + (y[i] as f32 - x[i] as f32) * k).round() as u8;
    Color32::from_rgb(mix(0), mix(1), mix(2))
}

fn bake(ctx: &Context, name: &str, stops: Stops, at: impl Fn(f32, f32) -> f32) -> TextureHandle {
    let (w, h) = (256, 160);
    let px = (0..w * h).map(|i| color_at(stops, at((i % w) as f32 / (w - 1) as f32, (i / w) as f32 / (h - 1) as f32))).collect();
    ctx.load_texture(name, ColorImage::new([w, h], px), TextureOptions::LINEAR)
}

impl Gradients {
    pub fn new(ctx: &Context) -> Self {
        let radial = |cx: f32, cy: f32, rx: f32, ry: f32| move |u: f32, v: f32| ((u - cx) / rx).hypot((v - cy) / ry);
        Gradients {
            tiles: vec![
                bake(ctx, "tile0", &[(0.0, 0xE88D78), (1.0, 0xB8708A)], |u, v| (u + v) / 2.0),
                bake(ctx, "tile1", &[(0.1, 0x3C0A24), (0.65, 0xA02B62), (1.0, 0xB84482)], radial(0.5, 0.45, 0.75, 0.8)),
                bake(ctx, "tile2", &[(0.15, 0x0A1412), (0.75, 0x345B4E), (1.0, 0x46725F)], radial(0.5, 0.45, 0.75, 0.8)),
                bake(ctx, "tile3", &[(0.12, 0x050A18), (0.75, 0x17377F), (1.0, 0x2856B8)], radial(0.5, 0.4, 0.75, 0.85)),
                bake(ctx, "tile4", &[(0.12, 0x3B46B0), (0.7, 0xA34622)], radial(0.78, 0.12, 0.75, 1.1)),
            ],
            stage: bake(ctx, "stage", &[(0.46, 0x16060F), (0.66, 0x8D2456), (0.84, 0xEA5796), (1.1, 0xD9A0C1)], radial(0.5, 0.5, 0.62, 0.8)),
            lilac: bake(ctx, "lilac", &[(0.0, 0xD9B3CF), (1.0, 0xC495B8)], |u, v| (0.2 * u + v) / 1.04),
        }
    }
}

const FULL: Rect = Rect { min: Pos2::ZERO, max: pos2(1.0, 1.0) };

pub fn textured(ui: &Ui, rect: Rect, radius: u8, tex: &TextureHandle) {
    ui.painter().add(epaint::RectShape::filled(rect, radius, Color32::WHITE).with_texture(tex.id(), FULL));
}

// ------------------------------------------------------- Bedienelemente

/// Einzeiliger Text, der am Ende mit "…" gekürzt wird.
pub fn elide(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = text::LayoutJob::single_section(text.replace('\n', " "), TextFormat::simple(font, color));
    job.wrap = text::TextWrapping::truncate_at_width(width);
    ui.painter().layout_job(job)
}

fn describe(r: &Response, kind: Role, ui: &Ui, text: &str) {
    r.widget_info(|| WidgetInfo::labeled(kind, ui.is_enabled(), text));
}

fn border(ui: &Ui, r: &Response, normal: Color32, accent: Color32) -> Stroke {
    Stroke::new(1.0, if ui.is_enabled() && (r.hovered() || r.has_focus()) { accent } else { normal })
}

pub struct Pill<'a> { pub text: &'a str, pub width: Option<f32>, pub height: f32, pub padding: f32, pub strong: bool }

impl<'a> Pill<'a> {
    pub fn new(text: &'a str) -> Self { Pill { text, width: None, height: 36.0, padding: 13.0, strong: false } }
    pub fn width(mut self, w: f32) -> Self { self.width = Some(w); self }
    pub fn big(mut self) -> Self { self.height = 44.0; self.padding = 18.0; self }
    /// Gefüllt: Hauptknopf oder eingeschalteter Umschalter.
    pub fn strong(mut self, on: bool) -> Self { self.strong = on; self }

    pub fn show(self, ui: &mut Ui, p: Palette) -> Response {
        let font = if self.strong && self.height > 40.0 { bold(14.0) } else { sans(14.0) };
        let (fill, color) = if self.strong { (p.on, p.on_text) } else { (p.input, p.text) };
        let galley = ui.painter().layout_no_wrap(self.text.into(), font, color);
        let width = self.width.unwrap_or(galley.size().x + 2.0 * self.padding).max(self.height);
        let (rect, r) = ui.allocate_exact_size(vec2(width, self.height), Sense::click());
        describe(&r, Role::Button, ui, self.text);
        ui.painter().rect(rect, (self.height / 2.0) as u8, fill, border(ui, &r, p.line, p.accent), StrokeKind::Inside);
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
        r.on_hover_cursor(CursorIcon::PointingHand)
    }
}

pub fn save_button(ui: &mut Ui, p: Palette) -> Response {
    let galley = ui.painter().layout_no_wrap("Speichern".into(), bold(14.0), p.on_text);
    let (rect, r) = ui.allocate_exact_size(vec2(galley.size().x + 65.0, 44.0), Sense::click());
    describe(&r, Role::Button, ui, "Speichern");
    ui.painter().rect(rect, 22, p.on, border(ui, &r, p.line, p.accent), StrokeKind::Inside);
    ui.painter().galley(pos2(rect.left() + 18.0, rect.center().y - galley.size().y / 2.0), galley, p.on_text);
    let c = pos2(rect.right() - 22.0, rect.center().y);
    ui.painter().circle_filled(c, 15.0, p.on_text);
    ui.painter().line(vec![c + vec2(-6.0, 0.5), c + vec2(-1.5, 5.0), c + vec2(6.5, -4.0)], Stroke::new(2.0, p.on));
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// Runder Knopf mit gebogenem Pfeil nach links.
pub fn undo_button(ui: &mut Ui, p: Palette) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
    describe(&r, Role::Button, ui, "Rückgängig");
    ui.painter().rect(rect, 22, p.input, border(ui, &r, p.line, p.accent), StrokeKind::Inside);
    let (c, pen) = (rect.center(), Stroke::new(1.8, p.text));
    let mut path = vec![c + vec2(-7.0, -3.0)];
    path.extend((0..=12).map(|i| {
        let a = std::f32::consts::PI * (i as f32 / 12.0 - 0.5);
        c + vec2(2.5 + 4.75 * a.cos(), 1.75 + 4.75 * a.sin())
    }));
    path.push(c + vec2(-3.0, 6.5));
    ui.painter().line(path, pen);
    ui.painter().line(vec![c + vec2(-3.0, -7.0), c + vec2(-7.0, -3.0), c + vec2(-3.0, 1.0)], pen);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// Dunkler Knopf mit pinkem Punkt.
pub fn record_button(ui: &mut Ui, p: Palette, text: &str) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
    describe(&r, Role::Button, ui, text);
    ui.painter().rect(rect, 26, p.on, Stroke::new(2.0, border(ui, &r, p.on, PINK).color), StrokeKind::Inside);
    let galley = elide(ui, text, bold(14.0), p.on_text, rect.width() - 70.0);
    ui.painter().galley(pos2(rect.left() + 20.0, rect.center().y - galley.size().y / 2.0), galley, p.on_text);
    let c = pos2(rect.right() - 26.0, rect.center().y);
    ui.painter().circle_filled(c, 19.0, Color32::WHITE);
    ui.painter().circle_filled(c, 6.5, PINK);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn switch(ui: &mut Ui, p: Palette, text: &str, on: &mut bool) -> Response {
    let galley = ui.painter().layout_no_wrap(text.into(), sans(14.0), p.text);
    let (rect, mut r) = ui.allocate_exact_size(vec2(galley.size().x + 50.0, 28.0), Sense::click());
    if r.clicked() { *on = !*on; r.mark_changed(); }
    r.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *on, text));
    ui.painter().galley(pos2(rect.left(), rect.center().y - galley.size().y / 2.0), galley, p.text);
    let track = Rect::from_center_size(pos2(rect.right() - 20.0, rect.center().y), vec2(40.0, 24.0));
    let fill = if *on { PINK } else { p.thumb };
    ui.painter().rect(track, 12, fill, border(ui, &r, fill, p.text), StrokeKind::Inside);
    let x = if *on { track.right() - 12.0 } else { track.left() + 12.0 };
    ui.painter().circle_filled(pos2(x, track.center().y), 8.0, Color32::WHITE);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// Schieberegler; liefert den neuen Wert, wenn der Nutzer ihn bewegt.
pub fn slider(ui: &mut Ui, p: Palette, id: Id, width: f32, value: f64, range: std::ops::RangeInclusive<f64>) -> Option<f64> {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 28.0), Sense::hover());
    let r = ui.interact(rect, id, Sense::click_and_drag());
    let (min, max) = (*range.start(), *range.end());
    r.widget_info(|| WidgetInfo::slider(ui.is_enabled(), value, "Zoom"));
    let (x0, x1) = (rect.left() + 11.0, rect.right() - 11.0);
    let mut new = None;
    if let Some(at) = r.interact_pointer_pos().filter(|_| r.dragged() || r.clicked()) {
        new = Some(min + (max - min) * ((at.x - x0) / (x1 - x0)).clamp(0.0, 1.0) as f64);
    }
    if r.has_focus() {
        ui.memory_mut(|m| m.set_focus_lock_filter(id, EventFilter { horizontal_arrows: true, ..Default::default() }));
        let step = ui.input(|i| i.num_presses(Key::ArrowRight) as f64 - i.num_presses(Key::ArrowLeft) as f64);
        if step != 0.0 { new = Some((value + step * 0.1).clamp(min, max)); }
    }
    let shown = new.unwrap_or(value).clamp(min, max);
    let x = x0 + (x1 - x0) * ((shown - min) / (max - min)) as f32;
    let y = rect.center().y;
    ui.painter().rect_filled(Rect::from_x_y_ranges(x0..=x1, y - 1.5..=y + 1.5), 1, p.thumb);
    let ring = if r.hovered() || r.dragged() || r.has_focus() { PINK } else { p.text };
    ui.painter().circle(pos2(x, y), 9.5, p.text, Stroke::new(3.0, ring));
    r.on_hover_cursor(CursorIcon::PointingHand);
    new.filter(|n| *n != value)
}

/// Auswahlliste; liefert den Index, wenn etwas anderes gewählt wurde.
pub fn dropdown<S: AsRef<str>>(ui: &mut Ui, p: Palette, id: impl std::hash::Hash + std::fmt::Debug, items: &[S], selected: Option<usize>, width: f32) -> Option<usize> {
    let current = selected.and_then(|i| items.get(i)).map_or("", |s| s.as_ref());
    let mut picked = None;
    ComboBox::from_id_salt(id).width(width).height(360.0).truncate().selected_text(current)
        .icon(move |ui, rect, _, _| {
            let c = rect.center();
            ui.painter().line(vec![c + vec2(-4.0, -2.0), c + vec2(0.0, 2.0), c + vec2(4.0, -2.0)], Stroke::new(1.5, p.muted));
        })
        .popup_style(StyleModifier::new(move |s| {
            style(s, p);
            s.spacing.interact_size.y = 30.0;
            s.spacing.button_padding = vec2(11.0, 5.0);
            s.visuals.window_fill = p.panel;
            for w in [&mut s.visuals.widgets.hovered, &mut s.visuals.widgets.active] { w.weak_bg_fill = p.selected; w.bg_stroke = Stroke::NONE; w.corner_radius = 10.into(); }
            s.visuals.widgets.inactive.corner_radius = 10.into();
        }))
        .show_ui(ui, |ui| for (i, item) in items.iter().enumerate() {
            if ui.selectable_label(Some(i) == selected, item.as_ref()).clicked() { picked = Some(i); }
        });
    picked.filter(|i| Some(*i) != selected)
}

/// Eingabefeld mit runden Ecken.
pub fn text_field(ui: &mut Ui, p: Palette, id: impl std::hash::Hash + std::fmt::Debug, text: &mut String, limit: usize, lines: usize, width: f32) -> Response {
    let edit = if lines > 1 { TextEdit::multiline(text).desired_rows(lines) } else { TextEdit::singleline(text) };
    let id = ui.make_persistent_id(id);
    let focus = ui.memory(|m| m.has_focus(id));
    let frame = Frame::new().fill(p.input).stroke(Stroke::new(1.0, if focus { p.accent } else { p.line })).corner_radius(18).inner_margin(Margin::symmetric(14, 9));
    ui.add(edit.id(id).char_limit(limit).desired_width(width).frame(frame))
}

pub fn title(ui: &mut Ui, p: Palette, text: &str) { ui.label(RichText::new(text).font(serif(25.0)).color(p.text)); }
pub fn caption(ui: &mut Ui, p: Palette, text: &str) {
    ui.add_space(12.0);
    ui.label(RichText::new(text).color(p.muted));
    ui.add_space(5.0);
}

/// App-Symbol: pinke Taste auf Schwarz.
pub fn icon() -> IconData {
    let n = 64usize;
    let inside = |x: f32, y: f32, half: f32, r: f32| {
        let (dx, dy) = (((x - 31.5).abs() - half + r).max(0.0), ((y - 31.5).abs() - half + r).max(0.0));
        dx.hypot(dy) <= r
    };
    let rgba = (0..n * n).flat_map(|i| {
        let (x, y) = ((i % n) as f32, (i / n) as f32);
        if inside(x, y, 17.0, 7.0) { [0xEA, 0x57, 0x96, 255] } else if inside(x, y, 30.0, 14.0) { [0x16, 0x06, 0x0F, 255] } else { [0; 4] }
    }).collect();
    IconData { rgba, width: n as u32, height: n as u32 }
}

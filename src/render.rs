use crate::catalog::{Augment, CATALOG, Module, UpgradeSpec};
use crate::model::{AugmentTotals, Progress, multiplier};
use resvg::{
    tiny_skia::{self, Pixmap, Transform},
    usvg,
};
use std::{fmt::Write, sync::LazyLock};

const BOLD: &[u8] = include_bytes!("../assets/SpaceGrotesk-Bold.ttf");
const MEDIUM: &[u8] = include_bytes!("../assets/SpaceGrotesk-Medium.ttf");
const WHITE: &str = "#f2f6ff";
const LABEL: &str = "#adbbd6";
const MINT: &str = "#73f5dc";
const PINK: &str = "#eba4ff";
const GOLD: &str = "#ffcf6d";
pub const BASE: u32 = 2880;
const HERO_HEIGHT: i32 = 310;
pub const OUTPUT: u32 = 3600;
pub const PREVIEW: u32 = 1800;

pub struct Image {
    pub png: Vec<u8>,
    pub height: u32,
    pub sections: [i32; 5],
}

// Share the system font index between the preview worker and exports.
static SVG_OPTIONS: LazyLock<usvg::Options<'static>> = LazyLock::new(|| {
    let mut opts = usvg::Options::default();
    let fonts = opts.fontdb_mut();
    for face in [BOLD, MEDIUM] {
        fonts.load_font_data(face.to_vec());
    }
    // Load the Windows fonts used for CJK names, symbols and module letters.
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("WINDIR") {
        for file in ["msjh.ttc", "seguisym.ttf", "segoeui.ttf", "times.ttf"] {
            let path = std::path::Path::new(&root).join("Fonts").join(file);
            if let Ok(data) = std::fs::read(path) {
                fonts.load_font_data(data);
            }
        }
    } else {
        fonts.load_system_fonts();
    }
    #[cfg(not(windows))]
    fonts.load_system_fonts();
    opts
});
static OWNED: LazyLock<Pixmap> = LazyLock::new(owned_mark);

pub fn card(data: &Progress, width: u32) -> Result<Image, String> {
    render_with(data, width, &crate::artwork::ART)
}

fn render_with(
    data: &Progress,
    width: u32,
    art: &crate::artwork::Artwork,
) -> Result<Image, String> {
    data.validate()?;
    let Layout {
        svg: xml,
        height: logical_height,
        sprites,
        sections,
    } = layout(data)?;
    let scale = width as f32 / BASE as f32;
    let height = logical_height * width / BASE;
    let mut canvas = Pixmap::new(width, height).ok_or("The image is too large.")?;
    canvas.fill(tiny_skia::Color::from_rgba8(25, 25, 27, 255));
    let tree = usvg::Tree::from_str(&xml, &SVG_OPTIONS).map_err(|e| e.to_string())?;
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut canvas.as_mut(),
    );
    for Placement {
        key,
        x,
        y,
        size,
        muted,
    } in sprites
    {
        let image = if key == "owned" {
            &*OWNED
        } else {
            art.images
                .get(key)
                .ok_or_else(|| format!("Missing built-in symbol for {key}."))?
        };
        let ratio = size as f32 * scale / image.width().max(image.height()) as f32;
        let dx = (x as f32 + size as f32 * 0.5) * scale - image.width() as f32 * ratio * 0.5;
        let dy = (y as f32 + size as f32 * 0.5) * scale - image.height() as f32 * ratio * 0.5;
        let tf = Transform::from_row(ratio, 0., 0., ratio, dx, dy);
        let style = tiny_skia::PixmapPaint {
            quality: tiny_skia::FilterQuality::Bilinear,
            opacity: if muted { 0.32 } else { 1.0 },
            ..Default::default()
        };
        canvas.draw_pixmap(0, 0, image.as_ref(), &style, tf, None);
    }
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_compression(if width == PREVIEW {
            png::Compression::Fast
        } else {
            png::Compression::Default
        });
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer
            .write_image_data(canvas.data())
            .map_err(|e| e.to_string())?;
    }
    Ok(Image {
        png,
        height,
        sections,
    })
}

fn measure(s: &str, size: f32, bold: bool) -> f32 {
    static BOLD_FACE: LazyLock<ttf_parser::Face<'static>> =
        LazyLock::new(|| ttf_parser::Face::parse(BOLD, 0).unwrap());
    static MEDIUM_FACE: LazyLock<ttf_parser::Face<'static>> =
        LazyLock::new(|| ttf_parser::Face::parse(MEDIUM, 0).unwrap());
    let face = if bold { &BOLD_FACE } else { &MEDIUM_FACE };
    let unit = face.units_per_em();
    s.chars()
        .map(|ch| {
            let advance = face
                .glyph_index(ch)
                .and_then(|id| face.glyph_hor_advance(id))
                .unwrap_or(unit);
            size * advance as f32 / unit as f32
        })
        .sum::<f32>()
        * 1.015
}

fn display_text(text: &str) -> &str {
    match text.trim() {
        "" => "—",
        value => value,
    }
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

struct Placement {
    muted: bool,
    key: &'static str,
    x: i32,
    y: i32,
    size: i32,
}

struct Poster {
    sprites: Vec<Placement>,
    svg: String,
}

impl Poster {
    fn new() -> Self {
        Self {
            sprites: Vec::new(),
            svg: include_str!("../assets/marks.svg").to_owned(),
        }
    }

    fn mark(&mut self, id: &str, x: i32, y: i32, size: i32) {
        let scale = size as f32 / 64.;
        write!(
            self.svg,
            r##"<use xlink:href="#{id}" transform="translate({x} {y}) scale({scale})"/>"##
        )
        .unwrap();
    }

    // All coordinates are in the same 2880-unit design space. Shrink long
    // single-line figures instead of converting or rounding large game values.
    fn text(
        &mut self,
        (x, y): (i32, i32),
        value: &str,
        max: i32,
        size: i32,
        color: &str,
        bold: bool,
    ) {
        let value = display_text(value);
        let size = (size as f32).min(max as f32 / measure(value, 1., bold));
        let weight = if bold { 700 } else { 500 };
        let baseline = y as f32 + size * 0.345;
        let value = xml(value);
        write!(self.svg, r#"<text x="{x}" y="{baseline}" font-size="{size}" font-weight="{weight}" fill="{color}">{value}</text>"#).unwrap();
    }

    fn rule(&mut self, x: i32, y: i32, end: i32, color: &str) {
        write!(
            self.svg,
            r#"<path d="M{x} {y}H{end}" fill="none" stroke="{color}" stroke-width="2"/>"#
        )
        .unwrap();
    }

    fn centered(&mut self, x: i32, y: i32, value: &str, max: i32, size: i32, color: &str) {
        let value = display_text(value);
        let w = measure(value, size as f32, true).ceil() as i32;
        self.text((x - w.min(max) / 2, y), value, max, size, color, true);
    }

    fn sprite(&mut self, key: &'static str, x: i32, y: i32, size: i32) {
        self.item_sprite(key, x, y, size, false);
    }

    fn item_sprite(&mut self, key: &'static str, x: i32, y: i32, size: i32, muted: bool) {
        self.sprites.push(Placement {
            key,
            x,
            y,
            size,
            muted,
        });
    }

    fn rounded(
        &mut self,
        (x, y, w, h): (i32, i32, i32, i32),
        radius: i32,
        fill: &str,
        stroke: &str,
        thickness: i32,
    ) {
        write!(self.svg,r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{radius}" fill="{fill}" stroke="{stroke}" stroke-width="{thickness}"/>"#).unwrap();
    }

    fn hero(&mut self, d: &Progress) {
        let player = d.player.trim();
        let date = d.date.trim();
        let has_profile = !player.is_empty() || !date.is_empty();
        let level_x = if has_profile { 184 } else { 390 };
        write!(
            self.svg,
            r##"<rect width="{BASE}" height="{HERO_HEIGHT}" fill="url(#night)"/>
            <rect x="2198" width="682" height="{HERO_HEIGHT}" fill="url(#logoGlow)"/>
            <rect x="{}" width="368" height="288" fill="url(#levelGlow)"/>
            <rect y="218" width="{BASE}" height="93" fill="url(#fade)"/>"##,
            level_x - 184
        )
        .unwrap();
        for n in 1..195 {
            let x = (n * 269 + 39) % BASE;
            let y = (n * 147 + n * n * 13) % 283;
            let r = if n % 9 == 0 { 1.8 } else { 0.85 };
            write!(
                self.svg,
                r##"<circle cx="{x}" cy="{y}" r="{r}" fill="#a2bbff" opacity=".37"/>"##
            )
            .unwrap();
        }
        self.sprite("game_logo", 2384, 0, HERO_HEIGHT);
        self.sprite("rank", level_x - 48, 15, 96);
        self.centered(level_x, 167, &d.level, 270, 126, "url(#ice)");
        self.centered(level_x, 248, "Research Level", 288, 35, MINT);

        if has_profile {
            self.svg
                .push_str(r##"<path d="M348 72V228" stroke="#37405a" stroke-width="2"/>"##);
        }
        if !player.is_empty() {
            let y = if date.is_empty() { 150 } else { 120 };
            self.mark("person", 382, y - 22, 44);
            self.text((440, y), player, 296, 46, WHITE, true);
        }
        if !date.is_empty() {
            let pos = if player.is_empty() {
                (382, 150)
            } else {
                (440, 181)
            };
            self.text(pos, date, 736 - pos.0, 33, LABEL, false);
        }
        let width = 462;
        let mut x = 764;
        for (key, label, value, color, fill, border) in [
            (
                "metabits",
                "Metabits Earned",
                &d.metabits,
                "#d2b7ff",
                "url(#meta)",
                "#756292",
            ),
            (
                "knowledge",
                "Knowledge Earned",
                &d.knowledge,
                "#ffce82",
                "url(#know)",
                "#987247",
            ),
            (
                "badge_ocean",
                "Event Badges",
                &d.event_badges,
                "#82eced",
                "url(#badges)",
                "#428889",
            ),
        ] {
            self.rounded((x, 54, width, 192), 24, fill, border, 2);
            let label_x = if key == "badge_ocean" {
                self.sprite("badge_tea", x + 17, 75, 60);
                self.sprite("badge_webb", x + 74, 75, 60);
                self.sprite(key, x + 40, 71, 70);
                146
            } else {
                self.sprite(key, x + 22, 72, 68);
                107
            };
            self.text(
                (x + label_x, 106),
                label,
                width - label_x - 14,
                34,
                color,
                true,
            );
            self.text((x + 32, 185), value, width - 62, 58, WHITE, true);
            x += width + 24;
        }
    }

    fn header(&mut self, x: i32, w: i32, gold: bool) {
        let (title, key, accent) = if gold {
            ("LOGITS", "logits", GOLD)
        } else {
            ("DARWINIUM", "darwinium", PINK)
        };
        let text_width = measure(title, 43., true) as i32;
        let mid = x + w / 2;
        self.rounded((x, HERO_HEIGHT, w, 86), 16, "url(#strip)", "none", 0);
        self.sprite(key, mid - text_width / 2 - 67, 320, 66);
        self.text(
            (mid - text_width / 2 + 15, 353),
            title,
            460,
            43,
            WHITE,
            true,
        );
        self.rounded((x, 325, 6, 56), 3, accent, "none", 0);
    }

    fn heading(
        &mut self,
        (x, y): (i32, i32),
        title: &str,
        counts: Option<(usize, usize)>,
        totals: Option<&AugmentTotals>,
    ) -> i32 {
        let accent = if x == RIGHT { GOLD } else { PINK };
        self.text((x + 2, y + 35), title, 245, 36, WHITE, true);
        let end = x + 3 + measure(title, 36., true) as i32;
        self.rule(x, y + 59, x + COL, "#414146");
        self.rounded((x, y + 57, end - x, 5), 2, accent, "none", 0);
        if let Some((owned, total)) = counts {
            let label = format!("{owned} / {total} owned");
            self.text((end + 24, y + 37), &label, 235, 26, accent, true);
            if let Some(totals) = totals {
                let width = (measure(&label, 26., true).ceil() as i32).min(235);
                self.augment_totals((x, y + 37), end + 24 + width, totals);
            }
        }
        y + 78
    }

    // The hand and the currency share one slot. A tap modifier is a single
    // effect and must be distinguishable from the regular production bonus.
    fn effect(&mut self, key: &'static str, x: i32, y: i32, size: i32, muted: bool) {
        if let Some(resource) = crate::catalog::tap_resource(key) {
            self.item_sprite("hand", x, y + size / 5, size * 4 / 5, muted);
            self.item_sprite(resource, x + size / 2, y, size / 2, muted);
        } else {
            self.item_sprite(key, x, y, size, muted);
        }
    }

    fn upgrade(&mut self, x: i32, y: i32, item: &'static UpgradeSpec, value: &str) {
        let muted = value
            .trim_start_matches('×')
            .replace(',', ".")
            .parse::<f64>()
            == Ok(1.);
        let (bg, border, fg, tint) = if !muted {
            ("url(#upgrade)", "#a35dbc", WHITE, "#ffe199")
        } else {
            (OFF, "#454049", MUTED, MUTED)
        };
        self.rounded((x, y, 448, 84), 15, bg, border, 3);
        self.rounded((x + 10, y + 10, 64, 64), 12, "#241d2b", border, 2);
        self.effect(&item.sprite, x + 16, y + 16, 52, muted);
        self.text((x + 91, y + 24), &item.name, 343, 25, fg, true);
        self.text((x + 91, y + 59), value, 341, 32, tint, true);
    }

    fn module(&mut self, x: i32, y: i32, item: &'static Module, owned: bool) {
        let (letter, icons) = (&item.letter, &item.effects);
        let c = &item.colors;
        let id = format!("module{x}_{y}");
        let fill = format!("url(#{id})");
        let (bg, border, fg, chip, rim, glyph) = if owned {
            write!(
                self.svg,
                r##"<defs><linearGradient id="{id}" x2="0.12" y2="1">
                <stop stop-color="{}"/><stop offset=".58" stop-color="{}"/>
                <stop offset="1" stop-color="{}"/></linearGradient></defs>"##,
                c.back, c.back, c.effect
            )
            .unwrap();
            (
                fill.as_str(),
                c.rim.as_str(),
                WHITE,
                c.effect.as_str(),
                c.edge.as_str(),
                c.glyph.as_str(),
            )
        } else {
            (OFF, "#41454b", MUTED, "#292b30", "#41454b", c.base.as_str())
        };
        self.rounded((x, y, 448, 95), 14, bg, border, 2);
        self.rounded((x + 12, y + 14, 62, 66), 10, "#171a24", rim, 1);
        let mid = x + 43;
        let ty = y + 63;
        write!(self.svg,r##"<text x="{mid}" y="{ty}" fill="{glyph}" text-anchor="middle" font-family="Times New Roman,Times,DejaVu Serif,Noto Serif,Liberation Serif,Segoe UI,DejaVu Sans,Space Grotesk" font-size="46">{letter}</text>"##).unwrap();
        let step = 56;
        let width = step * icons.len() as i32;
        self.text((x + 90, y + 47), &item.name, 338 - width, 31, fg, true);
        for (i, k) in icons.iter().enumerate() {
            let sx = x + 442 - width + step * i as i32;
            self.rounded((sx, y + 22, 49, 50), 10, chip, rim, 1);
            self.effect(k, sx + 4, y + 26, 42, !owned);
        }
    }

    // Keep the multipliers directly after the measured ownership count.
    fn augment_totals(&mut self, (column, y): (i32, i32), after: i32, totals: &AugmentTotals) {
        let metrics: &[(&str, &str, &str)] = if column == RIGHT {
            &[(
                "simulation_speed",
                "Simulation Speed",
                &totals.simulation_speed,
            )]
        } else {
            &[
                ("entropy", "Entropy", &totals.entropy),
                ("idea", "Idea", &totals.idea),
            ]
        };
        let divider = after + 20;
        let mut cursor = divider + 19;
        let space = column + COL - cursor - 5;
        write!(
            self.svg,
            r##"<path d="M{divider} {}v30" stroke="#62626b" stroke-width="2"/>"##,
            y - 15
        )
        .unwrap();

        let label_width = |s: &str| measure(s, 25., true).ceil() as i32 + 9;
        let labels: i32 = metrics.iter().map(|(_, label, _)| label_width(label)).sum();
        let values: Vec<_> = metrics
            .iter()
            .map(|(_, _, value)| (measure(value, 30., true).ceil() as i32).max(32))
            .collect();
        let natural = values.iter().sum::<i32>();
        // Long manual overrides keep their resource icons and full digits.
        let available = space - 42 * metrics.len() as i32 - 25 * (metrics.len() as i32 - 1);
        let with_labels = available - labels >= natural * 4 / 5;
        let budget = (available - if with_labels { labels } else { 0 }).min(natural);
        for (&(icon, label, value), width) in metrics.iter().zip(values) {
            self.sprite(icon, cursor, y - 18, 36);
            cursor += 42;
            if with_labels {
                let label_width = measure(label, 25., true).ceil() as i32;
                self.text((cursor, y), label, label_width, 25, WHITE, true);
                cursor += label_width + 9;
            }
            let span = budget * width / natural;
            self.text((cursor, y), value, span, 30, "#94ff94", true);
            cursor += span + 25;
        }
    }

    fn augment_grid(
        &mut self,
        column: i32,
        bottom: i32,
        items: &'static [Augment],
        selected: &[String],
        totals: &AugmentTotals,
    ) -> i32 {
        let top = self.heading(
            (column, START),
            "Augment",
            Some((selected.len(), items.len())),
            Some(totals),
        );
        let rows = items.len().div_ceil(3) as i32;
        let step = (bottom - top) / rows;
        for (x, y, item) in grid(items, (column, top), 3, step) {
            self.augment(
                x,
                y,
                item,
                selected.contains(&item.name),
                column == RIGHT,
                step,
            );
        }
        top + rows * step
    }

    fn augment(
        &mut self,
        x: i32,
        y: i32,
        item: &'static Augment,
        owned: bool,
        gold: bool,
        step: i32,
    ) {
        let height = step - 13;
        let name = item.name.as_str();
        let (stroke, fill, fg, thickness) = if !owned {
            ("#434348", OFF, MUTED, 2)
        } else if gold {
            ("#cba450", "url(#collectionGold)", WHITE, 3)
        } else {
            ("#bc7bbf", "url(#collection)", WHITE, 3)
        };
        let key = item.sprite.as_str();
        self.rounded((x, y, 294, height), 14, fill, stroke, thickness);
        let tall = height >= 142;
        if tall {
            let size = (height - 54).min(132);
            let top = y + (height - size - 31) / 2;
            self.rounded(
                (x + 147 - size / 2 - 3, top - 3, size + 6, size + 6),
                7,
                "#18171a",
                stroke,
                2,
            );
            self.item_sprite(key, x + 147 - size / 2, top, size, !owned);
            self.centered(x + 147, y + height - 22, name, 273, 26, fg);
        } else {
            let size = (height - 16).min(96);
            self.item_sprite(key, x + 9, y + (height - size) / 2, size, !owned);
            let label_x = x + size + 21;
            let space = 294 - size - 33;
            let center = y + height / 2;
            if let Some((first, second)) = split_name(name) {
                self.text((label_x, center - 12), first, space, 24, fg, true);
                self.text((label_x, center + 12), second, space, 24, fg, true);
            } else {
                self.text((label_x, center), name, space, 24, fg, true);
            }
        }
        if owned {
            let (sx, sy) = if tall {
                (x + 266, y + 27)
            } else {
                (x + 17, y + 15)
            };
            self.sprite("owned", sx - 15, sy - 15, 30);
        }
    }
}

const COL: i32 = 912;
const LEFT: i32 = 40;
const MID: i32 = 984;
const RIGHT: i32 = 1928;
const START: i32 = HERO_HEIGHT + 86;
const OFF: &str = "#26262a";
const MUTED: &str = "#a2a2af";

fn split_name(name: &str) -> Option<(&str, &str)> {
    if name.chars().count() <= 12 {
        return None;
    }
    let (at, _) = name
        .match_indices(' ')
        .min_by_key(|(pos, _)| pos.abs_diff(name.len() / 2))?;
    Some((&name[..at], &name[at + 1..]))
}

struct Layout {
    svg: String,
    height: u32,
    sections: [i32; 5],
    sprites: Vec<Placement>,
}

fn grid<T>(
    items: &[T],
    origin: (i32, i32),
    cols: usize,
    step: i32,
) -> impl Iterator<Item = (i32, i32, &T)> {
    let stride = if cols == 2 { 464 } else { 309 };
    items.iter().enumerate().map(move |(i, item)| {
        let x = origin.0 + (i % cols) as i32 * stride;
        let y = origin.1 + (i / cols) as i32 * step;
        (x, y, item)
    })
}

fn layout(d: &Progress) -> Result<Layout, String> {
    let shop = &*CATALOG;
    let mut p = Poster::new();
    p.hero(d);
    p.header(LEFT, COL * 2 + 32, false);
    p.header(RIGHT, COL, true);

    const UPGRADE_STEP: i32 = 98;
    const MODULE_STEP: i32 = 109;
    let upgrade_top = p.heading((LEFT, START), "Upgrade", None, None);
    for (x, y, item) in grid(&shop.upgrades, (LEFT, upgrade_top), 2, UPGRADE_STEP) {
        let value = match d.upgrades.iter().find(|entry| entry.name == item.name) {
            Some(entry) => multiplier(&entry.multiplier)?,
            None => "×1.00".into(),
        };
        p.upgrade(x, y, item, &value);
    }

    let module_top = upgrade_top + shop.upgrades.len().div_ceil(2) as i32 * UPGRADE_STEP;
    let module_y = p.heading(
        (LEFT, module_top),
        "Module",
        Some((d.modules.len(), shop.modules.len())),
        None,
    );
    for (x, y, item) in grid(&shop.modules, (LEFT, module_y), 2, MODULE_STEP) {
        p.module(x, y, item, d.modules.contains(&item.name));
    }

    let bottom = module_y + shop.modules.len().div_ceil(2) as i32 * MODULE_STEP;
    let totals = d.display_totals()?;
    p.augment_grid(MID, bottom, &shop.darwinium, &d.darwinium, &totals);
    let customize_y = p.augment_grid(RIGHT, bottom - 105, &shop.logits, &d.logits, &totals);
    p.rounded(
        (RIGHT, customize_y + 3, COL, 89),
        15,
        "url(#collectionGold)",
        "#b28c44",
        2,
    );
    p.text(
        (RIGHT + 28, customize_y + 48),
        "Customize",
        279,
        35,
        WHITE,
        true,
    );
    let value = multiplier(&d.customize)?;
    let value_width = (measure(&value, 40., true).ceil() as i32).clamp(40, 300);
    let value_x = RIGHT + COL - value_width - 24;
    let label = "Simulation Speed";
    let label_width = measure(label, 30., true).ceil() as i32;
    let label_x = value_x - 18 - label_width;
    p.sprite("simulation_speed", label_x - 55, customize_y + 25, 46);
    p.text(
        (label_x, customize_y + 48),
        label,
        label_width,
        30,
        WHITE,
        true,
    );
    p.text((value_x, customize_y + 48), &value, 300, 40, GOLD, true);
    let height = ((bottom + 36) as u32).next_multiple_of(8);
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{BASE}" height="{height}" font-family="Space Grotesk,Microsoft JhengHei,Segoe UI">{}</svg>"#,
        p.svg
    );
    Ok(Layout {
        svg,
        height,
        sections: [
            HERO_HEIGHT,
            module_top,
            HERO_HEIGHT,
            HERO_HEIGHT,
            customize_y,
        ],
        sprites: p.sprites,
    })
}

// The checkmark sits above the thumbnail. Drawing it with the base SVG
// would let opaque artwork cover it on the compact Logits tiles.
fn owned_mark() -> Pixmap {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-15 -15 30 30" width="90" height="90"><circle r="13" stroke="#97f5b2" stroke-width="1.4" fill="#164932"/><path d="M-6 0 -1 5 7 -5" stroke="#97f5b2" stroke-width="3.5" fill="none" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).unwrap();
    let mut canvas = Pixmap::new(90, 90).unwrap();
    resvg::render(&tree, Transform::default(), &mut canvas.as_mut());
    canvas
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{EXAMPLE, Upgrade};

    fn example() -> Progress {
        EXAMPLE.clone()
    }

    fn ownership_labels(data: &Progress) -> [String; 3] {
        [
            (data.modules.len(), CATALOG.modules.len()),
            (data.darwinium.len(), CATALOG.darwinium.len()),
            (data.logits.len(), CATALOG.logits.len()),
        ]
        .map(|(owned, total)| format!(">{owned} / {total} owned</text>"))
    }

    fn assert_ownership(card: &Layout, data: &Progress) {
        let mut remaining = card.svg.as_str();
        for label in ownership_labels(data) {
            remaining = remaining
                .split_once(&label)
                .unwrap_or_else(|| panic!("Missing or misplaced label {label}"))
                .1;
        }
        assert_eq!(
            card.sprites.iter().filter(|p| p.key == "owned").count(),
            data.darwinium.len() + data.logits.len()
        );
    }

    #[test]
    fn overview_keeps_the_level_together_and_statistics_equally_wide() {
        for (player, date) in [
            ("Nova", "2026-12-28"),
            ("Nova", ""),
            ("", "2026-12-28"),
            ("", ""),
        ] {
            let mut poster = Poster::new();
            let data = Progress {
                player: player.into(),
                date: date.into(),
                level: "86".into(),
                ..Default::default()
            };
            poster.hero(&data);
            let rank = poster.sprites.iter().find(|p| p.key == "rank").unwrap();
            let center = rank.x + rank.size / 2;
            assert_eq!(
                center,
                if player.is_empty() && date.is_empty() {
                    390
                } else {
                    184
                }
            );
            let mut previous_bottom = (rank.y + rank.size) as f32;
            for label in ["86", "Research Level"] {
                let before = poster
                    .svg
                    .split_once(&format!(">{label}</text>"))
                    .unwrap()
                    .0;
                let tag = before.rsplit_once("<text ").unwrap().1;
                let attr = |key: &str| {
                    tag.split_once(&format!("{key}=\""))
                        .unwrap()
                        .1
                        .split('"')
                        .next()
                        .unwrap()
                        .parse::<f32>()
                        .unwrap()
                };
                let size = attr("font-size");
                let text_center = attr("x") + measure(label, size, true) / 2.;
                assert!((text_center - center as f32).abs() < 1.);
                assert!(attr("y") - size * 0.75 > previous_bottom);
                previous_bottom = attr("y");
            }
            for x in [764, 1250, 1736] {
                assert!(
                    poster
                        .svg
                        .contains(&format!(r#"<rect x="{x}" y="54" width="462" height="192""#))
                );
            }
        }
    }

    #[test]
    fn level_icon_logo_and_customize_have_their_own_space() {
        for (level, factor) in [("", ""), ("86", "2.45"), ("12345678", "123456789012345678")] {
            let data = Progress {
                level: level.into(),
                customize: factor.into(),
                ..Default::default()
            };
            let card = layout(&data).unwrap();
            let logo = card.sprites.iter().find(|p| p.key == "game_logo").unwrap();
            assert!(
                logo.x >= 2198 && logo.x + logo.size <= BASE as i32 && logo.y + logo.size <= 310
            );
            let footer = card.svg.split_once(">Customize</text>").unwrap().1;
            let speed = footer.split_once(">Simulation Speed</text>").unwrap().1;
            let expected = if factor.is_empty() {
                "—".to_string()
            } else {
                format!("×{factor}")
            };
            assert!(speed.contains(&format!(">{expected}</text>")));
            assert!(card.sprites.iter().any(|p| p.key == "simulation_speed"
                && p.y > card.sections[4]
                && p.x > RIGHT + 220));
        }
    }

    #[test]
    fn all_three_columns_fit_landscape() {
        let d = example();
        let card = layout(&d).unwrap();
        assert!(card.height < BASE);
        assert_eq!(card.height % 8, 0);
        assert_ownership(&card, &d);
        for expected in [
            ">×7.4</text>",
            ">×3.8</text>",
            ">×18.71</text>",
            ">×2.45</text>",
        ] {
            assert!(card.svg.contains(expected), "{expected}");
        }
        let mut all = example();
        all.modules = CATALOG.modules.iter().map(|m| m.name.clone()).collect();
        all.darwinium = CATALOG.darwinium.iter().map(|a| a.name.clone()).collect();
        all.logits = CATALOG.logits.iter().map(|a| a.name.clone()).collect();
        all.upgrades = CATALOG
            .upgrades
            .iter()
            .map(|item| Upgrade {
                name: item.name.clone(),
                multiplier: "1.1".into(),
            })
            .collect();
        let full = layout(&all).unwrap();
        assert_eq!(full.height, card.height);
        assert_ownership(&full, &all);
        let modules = full
            .svg
            .split_once(">Module</text>")
            .unwrap()
            .1
            .split_once(">Augment</text>")
            .unwrap()
            .0;
        assert!(!modules.contains(['×', '%']));
        for p in full.sprites {
            assert!(
                p.x >= 0
                    && p.x + p.size <= BASE as i32
                    && p.y >= 0
                    && p.y + p.size <= full.height as i32
            );
            assert!(!p.muted);
        }
    }

    #[test]
    fn totals_stay_beside_the_count_with_long_values() {
        let mut d = example();
        d.total_overrides.entropy = "123456789123456789".into();
        d.total_overrides.idea = "987654321987654321".into();
        d.total_overrides.simulation_speed = "1.234567890123e105".into();
        let card = layout(&d).unwrap();
        let bar = |col, key| {
            card.sprites
                .iter()
                .find(|s| s.key == key && s.x >= col && s.x < col + COL)
                .unwrap()
        };
        let [_, darwinium, logits] = ownership_labels(&d);
        for (col, key, label, value) in [
            (MID, "entropy", &darwinium, &d.total_overrides.entropy),
            (MID, "idea", &darwinium, &d.total_overrides.idea),
            (
                RIGHT,
                "simulation_speed",
                &logits,
                &d.total_overrides.simulation_speed,
            ),
        ] {
            let icon = bar(col, key);
            let count = card.svg.find(label).unwrap();
            let amount = card.svg.find(&format!(">×{value}</text>")).unwrap();
            assert!(count < amount);
            assert_eq!(icon.y + icon.size / 2, START + 37);
            assert!(icon.x > col + 300 && icon.x + icon.size < col + COL);
        }
        assert!(!card.svg.contains("Augment total"));
    }

    #[test]
    fn unowned_items_stay_in_their_catalog_positions() {
        let empty = layout(&Progress::default()).unwrap();
        let partial = layout(&example()).unwrap();
        assert_eq!(empty.height, partial.height);
        assert_eq!(empty.sections, partial.sections);
        assert_eq!(
            empty.svg.matches(">×1.00</text>").count(),
            CATALOG.upgrades.len()
        );
        assert_ownership(&empty, &Progress::default());
        for item in CATALOG
            .upgrades
            .iter()
            .map(|item| &item.name)
            .chain(CATALOG.modules.iter().map(|item| &item.name))
        {
            assert!(empty.svg.contains(&format!(">{item}</text>")), "{item}");
        }
        assert!(
            empty
                .sprites
                .iter()
                .filter(|p| p.x < MID && p.y >= START)
                .all(|p| p.muted)
        );
        for (items, selected) in [
            (&CATALOG.darwinium, &EXAMPLE.darwinium),
            (&CATALOG.logits, &EXAMPLE.logits),
        ] {
            for item in items {
                let before = empty.sprites.iter().find(|p| p.key == item.sprite).unwrap();
                let after = partial
                    .sprites
                    .iter()
                    .find(|p| p.key == item.sprite)
                    .unwrap();
                assert_eq!((before.x, before.y), (after.x, after.y));
                assert!(before.muted);
                assert_eq!(after.muted, !selected.contains(&item.name));
            }
        }
    }

    #[test]
    fn owned_modules_use_their_catalog_colors() {
        let card = layout(&Progress {
            modules: vec!["Tau".into(), "Lambda".into()],
            ..Default::default()
        })
        .unwrap();
        for name in ["Lambda", "Tau"] {
            let colors = &CATALOG
                .modules
                .iter()
                .find(|m| m.name == name)
                .unwrap()
                .colors;
            assert!(
                card.svg
                    .contains(&format!(r#"stop-color="{}""#, colors.back))
            );
            assert!(card.svg.contains(&format!(r#"stroke="{}""#, colors.rim)));
        }
    }

    #[test]
    fn shop_order_is_independent_of_selection_order() {
        let mut d = example();
        d.upgrades.reverse();
        d.modules.reverse();
        d.darwinium.reverse();
        d.logits.reverse();
        d.event_badges = "0".into();
        let card = layout(&d).unwrap();
        let svg = &card.svg;
        assert!(svg.contains(">Event Badges</text>"));
        assert!(svg.contains(">0</text>"));
        for group in [
            [
                "Entropy Tapping Power",
                "Idea Tapping Power",
                "Primordial Boost",
            ],
            ["Alpha", "Beta", "Gamma"],
            ["Sea Pen", "Anteater", "Sphinx"],
            ["Capybara", "Hedgehog", "Gorilla"],
        ] {
            let indices = group.map(|name| svg.find(&format!(">{name}</text>")).unwrap());
            assert!(indices[0] < indices[1] && indices[1] < indices[2]);
        }
        // Use the icons to check the order of labels that wrap onto two lines.
        let order = ["great_wall", "great_library", "oxford"].map(|key| {
            card.sprites
                .iter()
                .position(|sprite| sprite.key == key)
                .unwrap()
        });
        assert!(order[0] < order[1] && order[1] < order[2]);
    }

    #[test]
    fn no_levels_or_invented_digits() {
        let mut d = example();
        d.upgrades[0].multiplier = "2".into();
        d.upgrades[1].multiplier = "1.250x".into();
        let markup = layout(&d).unwrap().svg;
        assert!(!markup.contains("Lv."));
        assert!(markup.contains(">×2</text>"));
        assert!(markup.contains(">×1.250</text>"));
        d.upgrades[0].multiplier = "3/5".into();
        assert!(d.validate().is_err());
    }

    #[test]
    fn alpha_has_two_effects_including_tap() {
        let module = CATALOG.modules.iter().find(|m| m.name == "Alpha").unwrap();
        assert_eq!(module.effects, ["primordial", "entropy_tap"]);
        let mut poster = Poster::new();
        poster.module(LEFT, START, module, true);
        let alpha = poster.sprites;
        assert_eq!(
            alpha.iter().map(|p| p.key).collect::<Vec<_>>(),
            ["primordial", "hand", "entropy"]
        );
        assert!(alpha[2].x < alpha[1].x + alpha[1].size);
        assert!(alpha[2].y < alpha[1].y);
    }

    #[test]
    fn incomplete_rows_and_escaped_player_names() {
        let d = Progress {
            player: "星辰 & <Nova>".into(),
            darwinium: vec!["Galileo's Telescope".into()],
            ..Default::default()
        };
        let card = layout(&d).unwrap();
        assert!(card.svg.contains("星辰 &amp; &lt;Nova&gt;"));
        assert_ownership(&card, &d);
        for cols in [2, 3] {
            let items = &CATALOG.modules[..=cols];
            let cells: Vec<_> = grid(items, (40, 12), cols, 90).collect();
            assert_eq!(cells.len(), items.len());
            assert_eq!((cells[cols].0, cells[cols].1), (40, 102));
        }
    }

    #[test]
    fn a_single_local_file_replaces_only_its_symbol() {
        use crate::artwork::Artwork;
        let folder = tempfile::tempdir().unwrap();
        let art = Artwork::load(folder.path().into());
        let render = |art| {
            let image = render_with(&example(), 720, art).unwrap();
            Pixmap::decode_png(&image.png).unwrap()
        };
        let before = render(&art);
        let mut icon = Pixmap::new(24, 24).unwrap();
        icon.fill(tiny_skia::Color::from_rgba8(11, 239, 47, 255));
        icon.save_png(folder.path().join("metabits.png")).unwrap();
        let partial = Artwork::load(folder.path().into());
        assert_eq!(partial.custom, 1);
        let after = render(&partial);
        // The same Metabits icon occurs in the overview, upgrades and modules.
        assert_eq!(after.pixel(205, 26), icon.pixel(0, 0));
        for sprite in layout(&example()).unwrap().sprites {
            let x = (sprite.x + sprite.size / 2) as u32 / 4;
            let y = (sprite.y + sprite.size / 2) as u32 / 4;
            assert_eq!(
                before.pixel(x, y) != after.pixel(x, y),
                sprite.key == "metabits",
                "{} at {x}, {y}",
                sprite.key,
            );
        }
    }

    #[test]
    fn module_letters_render_as_distinct_glyphs() {
        let mut d = example();
        d.modules = CATALOG.modules.iter().map(|m| m.name.clone()).collect();
        let image = card(&d, BASE).unwrap();
        let pixmap = Pixmap::decode_png(&image.png).unwrap();
        let first_row = image.sections[1] + 78;
        let glyph = |x| {
            let bounds = tiny_skia::IntRect::from_xywh(x + 16, first_row + 16, 54, 62).unwrap();
            pixmap.clone_rect(bounds).unwrap()
        };
        // Alpha and Beta have identical colors and frames.
        assert_ne!(glyph(LEFT), glyph(LEFT + 464));
    }

    #[test]
    #[ignore = "Requires an installed Traditional Chinese font"]
    fn chinese_names_render_as_distinct_glyphs() {
        let render_name = |name: &str| {
            let mut data = example();
            data.player = name.to_owned();
            card(&data, 960).unwrap().png
        };
        assert!(render_name("繁體中文") != render_name("玩家名稱"));
    }

    #[test]
    fn png_roundtrip() {
        let data = example();
        let small = card(&data, PREVIEW).unwrap();
        let full = card(&data, OUTPUT).unwrap();
        assert_eq!(full.height * PREVIEW, small.height * OUTPUT);
        assert_eq!(small.sections, full.sections);
        let image = Pixmap::decode_png(&full.png).unwrap();
        assert_eq!((image.width(), image.height()), (OUTPUT, full.height));
        assert_eq!(
            image.height() * BASE,
            layout(&data).unwrap().height * OUTPUT
        );
        assert!(image.pixels().iter().all(|p| p.alpha() == 255));
    }
}

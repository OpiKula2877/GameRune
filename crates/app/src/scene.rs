//! The landscapes behind the title bar and the name of a server. Their front
//! layer has the colour of the page below, so the window grows out of them.

use eframe::egui::{
    Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, epaint::Vertex, epaint::WHITE_UV, pos2, vec2,
};

pub const SCENES: usize = 5;

const fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

#[derive(Clone, Copy)]
enum Form {
    /// Peaks with a lit and a shaded side.
    Peaks,
    Pines,
    /// Towers and roofs.
    Houses,
    Hills,
}

struct Layer {
    form: Form,
    /// Where it stands and how high it reaches, as parts of the height.
    foot: f32,
    height: f32,
    /// How wide one peak or tree is, in points.
    wide: f32,
    color: Color32,
    lit: Color32,
}

struct Scene {
    sky: [Color32; 3],
    /// Sun or moon: across, down, radius, colour.
    light: (f32, f32, f32, Color32),
    stars: usize,
    layers: [Layer; 3],
}

const fn layer(form: Form, foot: f32, height: f32, wide: f32, color: u32, lit: u32) -> Layer {
    Layer {
        form,
        foot,
        height,
        wide,
        color: c(color),
        lit: c(lit),
    }
}

static ALL: [Scene; SCENES] = [
    // Fjord
    Scene {
        sky: [c(0x1D3448), c(0x2F5666), c(0x5F8480)],
        light: (0.71, 0.42, 21.0, c(0xE9D9B0)),
        stars: 0,
        layers: [
            layer(Form::Peaks, 0.86, 0.50, 190.0, 0x35586A, 0x477080),
            layer(Form::Peaks, 0.95, 0.44, 130.0, 0x26414F, 0x335565),
            layer(Form::Hills, 1.0, 0.16, 90.0, 0x1E303C, 0x1E303C),
        ],
    },
    // Forge
    Scene {
        sky: [c(0x2E1B26), c(0x5A2A2C), c(0x9C4A32)],
        light: (0.64, 0.66, 34.0, c(0xE98A4A)),
        stars: 0,
        layers: [
            layer(Form::Peaks, 0.90, 0.40, 230.0, 0x542C2E, 0x733A34),
            layer(Form::Peaks, 1.0, 0.52, 150.0, 0x351F27, 0x4A282B),
            layer(Form::Houses, 1.0, 0.24, 46.0, 0x231A22, 0x231A22),
        ],
    },
    // Pinewood
    Scene {
        sky: [c(0x162B2C), c(0x24463F), c(0x43695A)],
        light: (0.77, 0.38, 26.0, c(0xDDE3C0)),
        stars: 18,
        layers: [
            layer(Form::Peaks, 0.86, 0.34, 260.0, 0x2C5149, 0x386357),
            layer(Form::Pines, 0.94, 0.42, 30.0, 0x1F3C37, 0x274A43),
            layer(Form::Pines, 1.0, 0.36, 21.0, 0x172C2B, 0x1C3533),
        ],
    },
    // City
    Scene {
        sky: [c(0x282547), c(0x4A3A63), c(0x8B5E77)],
        light: (0.80, 0.52, 28.0, c(0xEBC2A4)),
        stars: 14,
        layers: [
            layer(Form::Hills, 0.86, 0.22, 170.0, 0x54416A, 0x54416A),
            layer(Form::Houses, 0.94, 0.52, 58.0, 0x393056, 0x463A65),
            layer(Form::Houses, 1.0, 0.28, 36.0, 0x272440, 0x2E2A4A),
        ],
    },
    // Frost
    Scene {
        sky: [c(0x1C2C4E), c(0x35557E), c(0x7296AE)],
        light: (0.60, 0.34, 15.0, c(0xEAF0EE)),
        stars: 22,
        layers: [
            layer(Form::Peaks, 0.90, 0.62, 160.0, 0x476B92, 0x86A6BE),
            layer(Form::Peaks, 1.0, 0.48, 105.0, 0x2E4A70, 0x587DA0),
            layer(Form::Pines, 1.0, 0.24, 18.0, 0x1E2F4A, 0x243855),
        ],
    },
];

/// The same landscape every time.
fn chance(seed: usize, n: usize) -> f32 {
    let mut x = (seed as u32 + 1).wrapping_mul(0x9E37_79B9) ^ (n as u32).wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 13;
    (x & 0xFFFF) as f32 / 65535.0
}

fn cut(painter: &Painter, points: Vec<Pos2>, color: Color32) {
    painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
}

/// `ground` is the colour of what lies under the scene.
pub fn paint(painter: &Painter, rect: Rect, look: u8, ground: Color32) {
    let look = usize::from(look) % SCENES;
    let scene = &ALL[look];
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    // Small ones are the same picture seen from further away.
    let scale = (rect.height() / 150.0).clamp(0.3, 1.25);
    sky(&painter, rect, scene);
    for n in 0..scene.stars {
        let at = |k| chance(look * 31 + k, n);
        let p = rect.min + vec2(at(1) * rect.width(), at(2) * rect.height() * 0.5);
        let size = (1.0 + 1.3 * at(3)) * scale.max(0.6);
        let diamond = [(0.0, -size), (size, 0.0), (0.0, size), (-size, 0.0)];
        let points = diamond.map(|(x, y)| p + vec2(x, y)).to_vec();
        cut(&painter, points, Color32::from_white_alpha(90));
    }
    let (across, down, radius, color) = scene.light;
    let center = rect.min + vec2(across * rect.width(), down * rect.height());
    disc(
        &painter,
        center,
        radius * scale * 1.7,
        color.gamma_multiply(0.13),
    );
    disc(&painter, center, radius * scale, color);
    for (n, layer) in scene.layers.iter().enumerate() {
        paint_layer(&painter, rect, layer, look * 7 + n, scale);
    }
    // The ground itself, broken off like the edge of a stone.
    let wide = 64.0 * scale;
    let mut x = rect.left() - wide * 0.4;
    let mut n = 0;
    let level = |n: usize| rect.bottom() - (3.0 + 9.0 * chance(look + 90, n)) * scale;
    while x < rect.right() {
        let next = x + wide * (0.5 + chance(look + 60, n));
        let points = vec![
            pos2(x, level(n)),
            pos2(next + 0.5, level(n + 1)),
            pos2(next + 0.5, rect.bottom() + 1.0),
            pos2(x, rect.bottom() + 1.0),
        ];
        cut(&painter, points, ground);
        (x, n) = (next, n + 1);
    }
}

fn sky(painter: &Painter, rect: Rect, scene: &Scene) {
    let mut mesh = Mesh::default();
    for (n, color) in scene.sky.iter().enumerate() {
        let y = rect.top() + rect.height() * [0.0, 0.5, 0.92][n];
        for x in [rect.left(), rect.right()] {
            mesh.vertices.push(Vertex {
                pos: pos2(x, y),
                uv: WHITE_UV,
                color: *color,
            });
        }
    }
    for i in [0, 2] {
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i + 1, i + 2, i + 3);
    }
    painter.add(Shape::mesh(mesh));
}

/// Twelve straight cuts look round enough, and hewn enough.
fn disc(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    let points = (0..12).map(|n| {
        let turn = (n as f32 + 0.5) / 12.0 * std::f32::consts::TAU;
        center + radius * vec2(turn.cos(), turn.sin())
    });
    cut(painter, points.collect(), color);
}

fn paint_layer(painter: &Painter, rect: Rect, layer: &Layer, seed: usize, scale: f32) {
    let foot = rect.top() + rect.height() * layer.foot;
    let full = rect.height() * layer.height;
    let bottom = rect.bottom() + 1.0;
    let wide = layer.wide * scale;
    let at = |k: usize, n: usize| chance(seed * 13 + k, n);
    // Everything below the foot belongs to the layer too.
    if foot < rect.bottom() {
        let below = Rect::from_min_max(pos2(rect.left(), foot - 0.5), rect.max);
        painter.rect_filled(below, 0.0, layer.color);
    }
    let count = (rect.width() / (wide * 0.62)) as usize + 3;
    for n in 0..count {
        let x = rect.left() + (n as f32 - 0.6 + 0.5 * at(1, n)) * wide * 0.62;
        match layer.form {
            Form::Peaks => {
                let height = full * (0.45 + 0.55 * at(2, n));
                let half = wide * (0.42 + 0.3 * at(3, n));
                let top = pos2(x, foot - height);
                let (left, right) = (x - half, x + half * 0.9);
                cut(
                    painter,
                    vec![
                        top,
                        pos2(right, foot),
                        pos2(right, bottom),
                        pos2(left, bottom),
                        pos2(left, foot),
                    ],
                    layer.color,
                );
                let ridge = pos2(x + half * 0.12, foot - height * 0.55);
                let end = pos2(x - half * 0.08, foot - height * 0.1);
                cut(painter, vec![top, ridge, end, pos2(left, foot)], layer.lit);
            }
            Form::Pines => {
                let height = full * (0.5 + 0.5 * at(2, n));
                let half = wide * 0.44;
                for (part, reach) in [(0.0, 0.52), (0.26, 0.78), (0.54, 1.0)] {
                    let top = pos2(x, foot - height * (1.0 - part));
                    let base = foot - height * (0.62 - part * 1.12).max(0.0);
                    let color = if part == 0.0 { layer.lit } else { layer.color };
                    let wing = half * reach;
                    cut(
                        painter,
                        vec![top, pos2(x + wing, base), pos2(x - wing, base)],
                        color,
                    );
                }
            }
            Form::Houses => {
                if at(4, n) < 0.22 {
                    continue;
                }
                let height = full * (0.25 + 0.75 * at(2, n));
                let half = wide * (0.16 + 0.2 * at(3, n));
                let slant = height * 0.22 * (at(5, n) - 0.5);
                let (left, right) = (x - half, x + half);
                cut(
                    painter,
                    vec![
                        pos2(left, foot - height - slant),
                        pos2(right, foot - height + slant),
                        pos2(right, bottom),
                        pos2(left, bottom),
                    ],
                    layer.color,
                );
                let side = left + half * 0.5;
                cut(
                    painter,
                    vec![
                        pos2(left, foot - height - slant),
                        pos2(side, foot - height - slant * 0.5),
                        pos2(side, foot),
                        pos2(left, foot),
                    ],
                    layer.lit,
                );
            }
            Form::Hills => {
                let height = full * (0.3 + 0.7 * at(2, n));
                let half = wide * 0.8;
                cut(
                    painter,
                    vec![
                        pos2(x - half * 0.3, foot - height),
                        pos2(x + half * 0.35, foot - height * 0.85),
                        pos2(x + half, foot),
                        pos2(x + half, bottom),
                        pos2(x - half, bottom),
                        pos2(x - half, foot),
                    ],
                    layer.color,
                );
            }
        }
    }
}

use gpui::{Bounds, Hsla, PathBuilder, Pixels, Point, Window, point, px};

pub fn draw_eq(window: &mut Window, bounds: Bounds<Pixels>, gains: &[i32; 10],
    selected: usize, muted: Hsla, accent: Hsla)
{
    let top = bounds.top() + px(8.);
    let height = (bounds.size.height - px(16.)).max(px(1.));
    let x = |i: usize| bounds.left() + bounds.size.width * ((i as f32 + 0.5) / 10.);
    let y = |gain: i32| top + height * ((12 - gain) as f32 / 24.);
    for gain in [-12, -6, 0, 6, 12] {
        stroke(window, [point(bounds.left(), y(gain)), point(bounds.right(), y(gain))],
            1., muted.opacity(if gain == 0 { 0.55 } else { 0.21 }));
    }
    for (i, gain) in gains.iter().enumerate() {
        stroke(window, [point(x(i), y(-12)), point(x(i), y(12))], 1., muted.opacity(0.26));
        stroke(window, [point(x(i), y(0)), point(x(i), y(*gain))], 2., accent.opacity(0.52));
    }
    stroke(window, gains.iter().enumerate().map(|(i, gain)| point(x(i), y(*gain))), 2., accent);
    for (i, gain) in gains.iter().enumerate() {
        let radius = if i == selected { 6. } else { 4. };
        let rect = Bounds { origin: point(x(i) - px(radius), y(*gain) - px(radius)),
            size: gpui::size(px(radius * 2.), px(radius * 2.)) };
        window.paint_quad(gpui::fill(rect, accent));
    }
}

fn stroke(window: &mut Window, points: impl IntoIterator<Item = Point<Pixels>>, width: f32, color: Hsla) {
    let mut path = PathBuilder::stroke(px(width));
    let mut vertices = points.into_iter();
    if let Some(first) = vertices.next() {
        path.move_to(first);
        for vertex in vertices {
            path.line_to(vertex);
        }
        if let Ok(path) = path.build() { window.paint_path(path, color); }
    }
}

pub fn glyph(window: &mut Window, bounds: Bounds<Pixels>, index: usize, color: Hsla) {
    let p = |x: f32, y: f32| point(bounds.origin.x + bounds.size.width * (x / 24.),
        bounds.origin.y + bounds.size.height * (y / 24.));
    let line = |window: &mut Window, vertices: &[(f32, f32)]| {
        stroke(window, vertices.iter().map(|&(x, y)| p(x, y)), 1.35, color);
    };
    let ellipse = |window: &mut Window, center: (f32, f32), radius: (f32, f32)| {
        stroke(window, (0..=24).map(|step| {
            let angle = step as f32 * std::f32::consts::TAU / 24.;
            p(center.0 + radius.0 * angle.cos(), center.1 + radius.1 * angle.sin())
        }), 1.2, color);
    };
    let cube = |window: &mut Window| {
        line(window, &[(12., 2.), (21., 7.), (21., 17.), (12., 22.), (3., 17.), (3., 7.), (12., 2.)]);
        line(window, &[(3., 7.), (12., 12.), (21., 7.)]);
        line(window, &[(12., 12.), (12., 22.)]);
    };
    match index {
        0 => cube(window),
        1 => {
            ellipse(window, (12., 12.), (9., 10.));
            ellipse(window, (12., 12.), (4., 10.));
        }
        2 => {
            line(window, &[(12., 2.), (21., 17.), (12., 22.), (3., 17.), (12., 2.), (12., 14.), (3., 17.)]);
            line(window, &[(12., 14.), (21., 17.)]);
        }
        3 => {
            for y in [6., 12., 18.] { ellipse(window, (12., y), (7., 3.)); }
            line(window, &[(5., 6.), (5., 18.)]);
            line(window, &[(19., 6.), (19., 18.)]);
        }
        4..=6 => {
            cube(window);
            if index == 4 { line(window, &[(8., 4.), (17., 9.), (17., 18.)]); }
            if index == 5 { line(window, &[(12., 2.), (12., 8.), (8., 10.)]); }
            if index == 6 { line(window, &[(3., 17.), (12., 12.), (21., 17.)]); }
        }
        7 => {
            ellipse(window, (12., 12.), (9., 9.));
            ellipse(window, (12., 12.), (3., 3.));
            for n in [1., 19.] {
                line(window, &[(12., n), (12., n + 4.)]);
                line(window, &[(n, 12.), (n + 4., 12.)]);
            }
        }
        8 => {
            for (y, x) in [(5., 9.), (12., 15.), (19., 9.)] {
                line(window, &[(4., y), (20., y)]);
                line(window, &[(x, y - 3.), (x, y + 3.)]);
            }
        }
        _ => line(window, &[(3., 21.), (3., 6.), (10., 6.), (13., 9.), (21., 9.), (21., 21.), (3., 21.)]),
    }
}

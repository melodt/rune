//! Coverage ramp for a small, simple concave outline. Each edge gets a half-pixel
//! strip on either side. Where strips overlap on a thin feature, use the lowest
//! coverage so the overlap does not overfill it.

use super::convex::{El, V, parse_complete};
use super::dynamic::IconData;
use super::anim::parse::{Tok, XmlScanner};
use super::{ctm_is_safe, view_box};
use rune_svg::Transform;

fn dot(a: V, b: V) -> f32 {
    a.x * b.x + a.y * b.y
}

fn cross(a: V, b: V) -> f32 {
    a.x * b.y - a.y * b.x
}

fn normal(v: V, winding: f32) -> V {
    V::new(-v.y, v.x) * (winding / v.x.hypot(v.y))
}

fn snap(point: V) -> V {
    V::new((point.x * 4.).round() * 0.25, (point.y * 4.).round() * 0.25)
}

fn map(transform: Transform, point: V) -> V {
    let mapped = transform.transform_point(rune_svg::Point::new(point.x, point.y));
    V::new(mapped.x, mapped.y)
}

fn flat_conic(points: &mut Vec<V>, start: V, control: V, end: V, weight: f32) {
    let evaluate = |t: f32| {
        let u = 1. - t;
        let middle = 2. * u * t * weight;
        (start * (u * u) + control * middle + end * (t * t)) * (1. / (u * u + middle + t * t))
    };
    let mid = evaluate(0.5) - (start + end) * 0.5;
    if dot(mid, mid) > 0.25 * 0.25 {
        points.push(snap(evaluate(0.5)));
    }
    points.push(snap(end));
}

fn polygon(path: &str, transform: Transform) -> Option<Vec<V>> {
    let elements = parse_complete(path)?;
    let [El::Move(start), interior @ .., El::Close] = elements.as_slice() else {
        return None;
    };
    let mut last = map(transform, *start);
    let mut points = vec![snap(last)];
    for element in interior {
        match *element {
            El::Line(point) => {
                last = map(transform, point);
                points.push(snap(last));
            }
            El::Conic(control, end, weight) => {
                let end = map(transform, end);
                flat_conic(&mut points, last, map(transform, control), end, weight);
                last = end;
            }
            _ => return None,
        }
    }
    points.dedup();
    if points.last() == points.first() {
        points.pop();
    }
    (3..=32).contains(&points.len()).then_some(points)
}

fn offset(polygon: &[V], distance: f32, winding: f32) -> Option<Vec<V>> {
    let count = polygon.len();
    (0..count)
        .map(|index| {
            let point = polygon[index];
            let before = normal(point - polygon[(index + count - 1) % count], winding);
            let after = normal(polygon[(index + 1) % count] - point, winding);
            let bisector = 1. + dot(before, after);
            (bisector >= 0.1).then(|| snap(point + (before + after) * (distance / bisector)))
        })
        .collect()
}

fn contains(point: V, polygon: &[V]) -> bool {
    polygon
        .iter()
        .enumerate()
        .fold(false, |inside, (index, &a)| {
            let b = polygon[(index + 1) % polygon.len()];
            let d = b - a;
            let p = point - a;
            let crosses = (a.y > point.y) != (b.y > point.y) && p.x < d.x * p.y / d.y;
            inside ^ crosses
        })
}

struct Triangle {
    start: V,
    side_b: V,
    side_c: V,
    determinant: f32,
    alpha: [f32; 3],
}

impl Triangle {
    fn new(a: V, b: V, c: V, alpha: [f32; 3]) -> Self {
        Self {
            start: a,
            side_b: b - a,
            side_c: c - a,
            determinant: cross(b - a, c - a),
            alpha,
        }
    }

    fn coverage(&self, sample: V) -> Option<f32> {
        if self.determinant == 0. {
            return None;
        }
        let p = sample - self.start;
        let b = cross(p, self.side_c);
        let c = cross(self.side_b, p);
        let a = self.determinant - b - c;
        let sign = self.determinant.signum();
        if (a * sign).min(b * sign).min(c * sign) < 0. {
            return None;
        }
        let sum = a * self.alpha[0] + b * self.alpha[1] + c * self.alpha[2];
        Some(255. * sum / self.determinant)
    }
}

/// Accept only the markup whose fill semantics this rasterizer implements.
fn single_fill_path(body: &str) -> Option<&str> {
    if body.len() > 2048 {
        return None;
    }
    let mut scanner = XmlScanner::new(body);
    let Tok::Open {
        tag: "path",
        attrs,
        self_closing,
    } = scanner.next_token()??
    else {
        return None;
    };
    let ([("fill", "currentColor"), ("d", path)] | [("d", path), ("fill", "currentColor")]) =
        attrs.as_slice()
    else {
        return None;
    };
    if !self_closing && !matches!(scanner.next_token()?, Some(Tok::Close("path"))) {
        return None;
    }
    scanner.next_token()?.is_none().then_some(*path)
}

fn orient(a: V, b: V, c: V) -> f32 {
    cross(b - a, c - a)
}

fn edge_intersects(a: V, b: V, c: V, d: V) -> bool {
    let overlaps = |a: f32, b: f32, c: f32, d: f32| a.min(b) <= c.max(d) && c.min(d) <= a.max(b);
    overlaps(a.x, b.x, c.x, d.x)
        && overlaps(a.y, b.y, c.y, d.y)
        && orient(a, b, c) * orient(a, b, d) <= 0.0
        && orient(c, d, a) * orient(c, d, b) <= 0.0
}

fn within_canvas(points: &[V], side: u32) -> bool {
    let bounds = 0.0..=side as f32;
    points
        .iter()
        .all(|v| bounds.contains(&v.x) && bounds.contains(&v.y))
}

pub(super) fn rasterize(
    icon: IconData<'_>,
    side: u32,
    size: f32,
    phase: [i8; 2],
) -> Option<Vec<u8>> {
    if !(4..=48).contains(&side) {
        return None;
    }
    let path = single_fill_path(icon.body)?;
    let mut transform = view_box::transform(icon.view_box()?, size);
    transform.x += f32::from(phase[0]) * 0.25;
    transform.y += f32::from(phase[1]) * 0.25;
    if !ctm_is_safe(transform) {
        return None;
    }
    let polygon = polygon(path, transform)?;
    if !within_canvas(&polygon, side) {
        return None;
    }
    let count = polygon.len();
    let edges = || {
        polygon
            .iter()
            .copied()
            .zip(polygon.iter().copied().cycle().skip(1))
    };
    let area: f32 = edges().map(|(a, b)| cross(a, b)).sum();
    if area == 0.0
        || !(0..count).any(|i| {
            orient(
                polygon[i],
                polygon[(i + 1) % count],
                polygon[(i + 2) % count],
            ) * area
                < 0.0
        })
    {
        return None;
    }
    // Reject crossings or touches between non-adjacent edges of the snapped outline.
    for (i, (a, b)) in edges().enumerate() {
        let end = count - usize::from(i == 0);
        if edges()
            .take(end)
            .skip(i + 2)
            .any(|(c, d)| edge_intersects(a, b, c, d))
        {
            return None;
        }
    }
    let winding = area.signum();
    let inner = offset(&polygon, 0.5, winding)?;
    let outer = offset(&polygon, -0.5, winding)?;
    if !within_canvas(&outer, side) {
        return None;
    }
    let mut bands = Vec::with_capacity(count * 2);
    for index in 0..count {
        let next = (index + 1) % count;
        bands.push(Triangle::new(
            outer[index],
            outer[next],
            inner[index],
            [0., 0., 1.],
        ));
        bands.push(Triangle::new(
            inner[index],
            outer[next],
            inner[next],
            [1., 0., 1.],
        ));
    }

    let mut mask = Vec::with_capacity((side * side) as usize);
    for y in 0..side {
        for x in 0..side {
            let sample = V::new(x as f32 + 0.5, y as f32 + 0.5);
            let coverage = bands
                .iter()
                .filter_map(|triangle| triangle.coverage(sample))
                .reduce(f32::min)
                .unwrap_or_else(|| {
                    if contains(sample, &inner) && contains(sample, &polygon) {
                        255.
                    } else {
                        0.
                    }
                });
            mask.push(coverage.clamp(0., 255.).round_ties_even() as u8);
        }
    }
    Some(mask)
}

#[cfg(test)]
#[path = "coverage_bands_tests.rs"]
mod tests;

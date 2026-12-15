//! Area geometry: polygon tests, random points inside it, and curved paths that stay inside.

pub type Pt = (f64, f64);

/// Tolerance in pixels for rounding to integers at the edges.
const EDGE_TOLERANCE: f64 = 1.0;

pub fn distance(a: Pt, b: Pt) -> f64 {
    (b.0 - a.0).hypot(b.1 - a.1)
}

pub fn contains(poly: &[[i32; 2]], p: Pt) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = (poly[i][0] as f64, poly[i][1] as f64);
        let (xj, yj) = (poly[j][0] as f64, poly[j][1] as f64);
        if (yi > p.1) != (yj > p.1) && p.0 < (xj - xi) * (p.1 - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside || dist_to_edges(poly, p) <= EDGE_TOLERANCE
}

fn dist_to_edges(poly: &[[i32; 2]], p: Pt) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| {
            let a = (poly[i][0] as f64, poly[i][1] as f64);
            let b = (poly[(i + 1) % n][0] as f64, poly[(i + 1) % n][1] as f64);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len2 = dx * dx + dy * dy;
            let t = if len2 == 0.0 {
                0.0
            } else {
                (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
            };
            ((p.0 - a.0 - t * dx).powi(2) + (p.1 - a.1 - t * dy).powi(2)).sqrt()
        })
        .fold(f64::INFINITY, f64::min)
}

fn bbox(poly: &[[i32; 2]]) -> (f64, f64, f64, f64) {
    let xs = poly.iter().map(|p| p[0] as f64);
    let ys = poly.iter().map(|p| p[1] as f64);
    (
        xs.clone().fold(f64::INFINITY, f64::min),
        ys.clone().fold(f64::INFINITY, f64::min),
        xs.fold(f64::NEG_INFINITY, f64::max),
        ys.fold(f64::NEG_INFINITY, f64::max),
    )
}

pub fn random_point(poly: &[[i32; 2]]) -> Option<(i32, i32)> {
    let (x1, y1, x2, y2) = bbox(poly);
    (0..5000).find_map(|_| {
        let p = (
            x1 + fastrand::f64() * (x2 - x1),
            y1 + fastrand::f64() * (y2 - y1),
        );
        let r = (p.0.round(), p.1.round());
        contains(poly, r).then_some((r.0 as i32, r.1 as i32))
    })
}

/// Steps of a path from `from` to `to`. With `check`, every step stays inside the polygon
/// (concave polygons too). Returns None if no valid curve exists.
pub fn path(
    poly: &[[i32; 2]],
    from: Pt,
    to: Pt,
    steps: usize,
    check: bool,
) -> Option<Vec<(i32, i32)>> {
    let dist = distance(from, to);
    for attempt in 0..40 {
        // Each attempt is straighter than the one before. The last one is a straight line.
        let spread = (dist * 0.3).max(15.0) * (1.0 - attempt as f64 / 39.0);
        let ctrl = |t: f64| {
            (
                from.0 + (to.0 - from.0) * t + (fastrand::f64() * 2.0 - 1.0) * spread,
                from.1 + (to.1 - from.1) * t + (fastrand::f64() * 2.0 - 1.0) * spread,
            )
        };
        let (c1, c2) = (ctrl(0.3), ctrl(0.7));
        let mut pts = Vec::with_capacity(steps);
        let mut ok = true;
        for i in 1..=steps {
            let u = i as f64 / steps as f64;
            let t = u * u * (3.0 - 2.0 * u); // speeds up and slows down like a hand
            let (a, b, c, d) = (
                (1.0 - t).powi(3),
                3.0 * (1.0 - t).powi(2) * t,
                3.0 * (1.0 - t) * t * t,
                t.powi(3),
            );
            let mut p = (
                a * from.0 + b * c1.0 + c * c2.0 + d * to.0,
                a * from.1 + b * c1.1 + c * c2.1 + d * to.1,
            );
            if i < steps {
                let jit = (
                    p.0 + fastrand::f64() * 1.6 - 0.8,
                    p.1 + fastrand::f64() * 1.6 - 0.8,
                );
                if !check || contains(poly, (jit.0.round(), jit.1.round())) {
                    p = jit;
                }
            }
            let r = (p.0.round(), p.1.round());
            if check && !contains(poly, r) {
                ok = false;
                break;
            }
            pts.push((r.0 as i32, r.1 as i32));
        }
        if ok {
            return Some(pts);
        }
    }
    None
}

pub fn rect_from_corners(a: [i32; 2], b: [i32; 2]) -> Vec<[i32; 2]> {
    let (x1, x2) = (a[0].min(b[0]), a[0].max(b[0]));
    let (y1, y2) = (a[1].min(b[1]), a[1].max(b[1]));
    vec![[x1, y1], [x2, y1], [x2, y2], [x1, y2]]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l_shape() -> Vec<[i32; 2]> {
        vec![
            [0, 0],
            [400, 0],
            [400, 100],
            [100, 100],
            [100, 400],
            [0, 400],
        ]
    }

    #[test]
    fn random_points_fall_inside() {
        let rect = rect_from_corners([800, 600], [100, 100]);
        for _ in 0..2000 {
            let (x, y) = random_point(&rect).unwrap();
            assert!((100..=800).contains(&x) && (100..=600).contains(&y));
        }
    }

    #[test]
    fn paths_stay_inside_concave_polygon_and_end_on_target() {
        let poly = l_shape();
        for _ in 0..500 {
            let a = random_point(&poly).unwrap();
            let b = random_point(&poly).unwrap();
            let from = (a.0 as f64, a.1 as f64);
            let to = (b.0 as f64, b.1 as f64);
            if let Some(pts) = path(&poly, from, to, 60, true) {
                assert!(
                    pts.iter()
                        .all(|&(x, y)| contains(&poly, (x as f64, y as f64)))
                );
                assert_eq!(*pts.last().unwrap(), b);
            }
        }
    }

    #[test]
    fn point_outside_concave_notch_is_rejected() {
        assert!(!contains(&l_shape(), (300.0, 300.0)));
        assert!(contains(&l_shape(), (50.0, 300.0)));
    }
}

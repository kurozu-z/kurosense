use eframe::egui::*;
use serde_json::Value;
type C = Color32;
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Contact {
    id: u8,
    pub(crate) u: f32,
    pub(crate) v: f32,
}

fn contact(id: u64, x: &Value, y: &Value) -> Option<Contact> {
    if id > 127 { return None; }
    let x = x.as_f64().filter(|x| x.is_finite())?;
    let y = y.as_f64().filter(|y| y.is_finite())?;
    Some(Contact {
        id: id as u8,
        u: (x / 1919.).clamp(0., 1.) as f32,
        v: (y / 1079.).clamp(0., 1.) as f32,
    })
}

fn contacts(s: &Value) -> [Option<Contact>; 2] {
    if let Some(slots) = s.get("touches") {
        return [0, 1].map(|i| {
            let t = slots.get(i)?;
            contact(t["id"].as_u64()?, &t["x"], &t["y"])
        });
    }
    // Older frame producers supplied only the first finger.
    let first = s["touch"].as_array().filter(|a| a.len() == 2)
        .and_then(|a| contact(0, &a[0], &a[1]));
    [first, None]
}

#[derive(Clone, Copy, Default)]
struct TouchTracker {
    ids: [Option<u8>; 2],
}

impl TouchTracker {
    fn arrange(&mut self, contacts: [Option<Contact>; 2]) -> [Option<Contact>; 2] {
        // Keep the visual identity of a held finger, even if HID swaps its slots.
        for slot in &mut self.ids {
            if let Some(id) = *slot {
                if !contacts.iter().flatten().any(|c| c.id == id) {
                    *slot = None;
                }
            }
        }
        let mut result = [None; 2];
        for c in contacts.into_iter().flatten() {
            let i = self.ids.iter().position(|id| *id == Some(c.id))
                .or_else(|| self.ids.iter().position(Option::is_none));
            if let Some(i) = i {
                self.ids[i] = Some(c.id);
                result[i] = Some(c);
            }
        }
        result
    }
}

pub(crate) fn touch_markers(p: &Painter, s: &Value) -> [Option<Contact>; 2] {
    p.ctx().data_mut(|data| {
        let id = Id::new("controller-touch-visual-lanes");
        let mut tracker = data.get_temp::<TouchTracker>(id).unwrap_or_default();
        let result = tracker.arrange(contacts(s));
        data.insert_temp(id, tracker);
        result
    })
}

fn marker_radii(centers: [Option<Pos2>; 2], radius: f32) -> [f32; 2] {
    let overlap = match centers {
        [Some(a), Some(b)] => a.distance(b) < radius * 0.65,
        _ => false,
    };
    [radius, if overlap { radius * 0.50 } else { radius }]
}

pub(crate) fn draw_touch_markers(p: &Painter, centers: [Option<Pos2>; 2], radius: f32) {
    let radii = marker_radii(centers, radius);
    for (lane, center) in centers.into_iter().enumerate() {
        if let Some(center) = center {
            touch_marker(p, center, radii[lane], lane);
        }
    }
}

fn touch_marker(p: &Painter, center: Pos2, radius: f32, lane: usize) {
    let color = if lane == 0 {
        C::from_rgb(149, 192, 255)
    } else {
        C::from_rgb(131, 234, 193)
    };
    p.circle_filled(center, radius, C::from_rgb(18, 27, 39));
    p.circle_filled(center, radius * 0.77, color);
    if lane == 1 {
        // Shape as well as colour separates two simultaneously held fingers.
        p.circle_filled(center, radius * 0.37, C::from_rgb(18, 27, 39));
    }
}

fn home_touch_position(c: Contact) -> Vec2 {
    // Finger centres are inset from the actual trapezoidal cap, including their
    // 5px marker radius; the usable width tapers towards the lower edge.
    let half = 57. - 9. * c.v;
    vec2((2. * c.u - 1.) * half, 29. + 42. * c.v)
}

fn dpad_mask(hat: u8) -> u8 {
    [1, 3, 2, 6, 4, 12, 8, 9, 0, 0, 0, 0, 0, 0, 0, 0][(hat & 15) as usize]
}

fn dpad_rotate(i: usize, p: Vec2) -> Vec2 {
    match i {
        1 => vec2(-p.y, p.x),
        2 => -p,
        3 => vec2(p.y, -p.x),
        _ => p,
    }
}

fn dpad_outline(i: usize) -> Vec<Vec2> {
    // Narrow individual caps, with the stock DualSense inward taper.
    let points = [
        vec2(-7.5, -24.2),
        vec2(7.5, -24.2),
        vec2(7.5, -13.),
        vec2(0., -3.6),
        vec2(-7.5, -13.),
    ];
    let n = points.len();
    let mut rounded = Vec::with_capacity(9 * n);
    for j in 0..n {
        let point = points[j];
        let prev = points[(j + n - 1) % n] - point;
        let next = points[(j + 1) % n] - point;
        let radius = [3.4, 3.4, 2.7, 2.4, 2.7][j];
        let a = point + prev.normalized() * radius;
        let b = point + next.normalized() * radius;
        for t in [0., 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.] {
            let q = a * ((1.-t)*(1.-t)) + point * (2.*t*(1.-t)) + b * (t*t);
            rounded.push(dpad_rotate(i, q));
        }
    }
    rounded
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn all_hat_positions_preserve_diagonal_activation() {
        assert_eq!((0..16).map(dpad_mask).collect::<Vec<_>>(),
            vec![1, 3, 2, 6, 4, 12, 8, 9, 0, 0, 0, 0, 0, 0, 0, 0]);
        for i in 0..4 {
            let outline = dpad_outline(i);
            assert!(outline.iter().all(|&p| {
                let local = dpad_rotate((4-i)%4, p);
                local.y < -3. && local.y >= -24.3 && local.x.abs() <= 7.6
            }));
            assert_eq!(outline.len(), 45);
        }
    }

    #[test]
    fn marker_identity_survives_reorder_lift_and_new_finger() {
        let mut t = TouchTracker::default();
        let a = json!({"id":9,"x":1919,"y":1079});
        let b = json!({"id":11,"x":0,"y":0});
        let c = json!({"id":18,"x":900,"y":500});
        let two = contacts(&json!({"touches":[a.clone(),b.clone()]}));
        let res = t.arrange(two);
        assert_eq!((res[0].unwrap().id, res[1].unwrap().id), (9,11));
        assert_eq!(t.arrange(contacts(&json!({"touches":[b.clone(),a.clone()]}))), res);
        assert_eq!(t.arrange(contacts(&json!({"touches":[b.clone(),null]}))),
            [None, res[1]]);
        let more = t.arrange(contacts(&json!({"touches":[b,c]})));
        assert_eq!((more[0].unwrap().id, more[1].unwrap().id), (18,11));
        assert_eq!(t.arrange(contacts(&json!({"touches":[null,null],"touch":[5,5]}))), [None,None]);
    }

    #[test]
    fn coincident_fingers_remain_visually_distinct() {
        let same = [Some(pos2(10.,10.)); 2];
        assert_eq!(marker_radii(same, 5.), [5.,2.5]);
        assert_eq!(marker_radii([same[0],None], 5.), [5.,5.]);
        assert_eq!(marker_radii([same[0],Some(pos2(30.,10.))], 5.), [5.,5.]);
    }

    #[test]
    fn legacy_contact_and_home_marker_bounds() {
        let c = contacts(&json!({"touch":[-20,5000]}))[0].unwrap();
        assert_eq!((c.u,c.v), (0.,1.));
        assert!(contacts(&json!({"touch":[0,null]}))[0].is_none());
        for u in [0.,1.] {
            for v in [0.,1.] {
                let pos = home_touch_position(Contact{id:0,u,v});
                assert!(pos.y-5. >= 21. && pos.y+5. <= 78.);
                let edge_x = 66. - 10. * ((pos.y+5.-21.)/52.).min(1.);
                assert!(pos.x.abs()+5. <= edge_x);
            }
        }
    }
}

// A live, symmetric front view. Coordinates are in controller space.
pub fn draw(p: &Painter, center: Pos2, scale: f32, s: &Value, rgb: C, players: Option<u8>) {
    let at = |x: f32, y: f32| center + vec2(x, y - 105.) * scale;
    let rect =
        |x: f32, y: f32, w: f32, h: f32| Rect::from_center_size(at(x, y), vec2(w, h) * scale);
    let gray = |v| C::from_rgb(v, v + 1, v + 6);
    let black = gray(14);
    let charcoal = gray(36);
    let pearl = C::from_rgb(221, 220, 232);
    let glow = |a| C::from_rgba_unmultiplied(rgb.r(), rgb.g(), rgb.b(), a);
    let key = |i: usize| s["keys"][i].as_u64().unwrap_or(if i == 0 { 8 } else { 0 }) as u8;
    let line = |ps: &[(f32, f32)], w: f32, c: C| {
        p.add(Shape::line(
            ps.iter().map(|&(x, y)| at(x, y)).collect(),
            Stroke::new(w * scale, c),
        ));
    };
    let poly = |ps: &[(f32, f32)], c: C| {
        p.add(Shape::convex_polygon(
            ps.iter().map(|&(x, y)| at(x, y)).collect(),
            c,
            Stroke::NONE,
        ));
    };
    let disk = |x: f32, y: f32, r: f32, c: C| {
        p.circle_filled(at(x, y), r * scale, c);
    };
    let round = |x: f32, y: f32, w: f32, h: f32, r: f32, c: C| {
        p.rect_filled(rect(x, y, w, h), r * scale, c);
    };
    let ring = |x: f32, y: f32, r: f32, w: f32, c: C| {
        p.circle_stroke(at(x, y), r * scale, Stroke::new(w * scale, c));
    };
    for i in (1..=16).rev() {
        let k = i as f32;
        p.add(Shape::ellipse_filled(
            at(0., 173.),
            vec2(139. + k * 3., 15. + k * 1.4) * scale,
            C::from_black_alpha(6),
        ));
    }
    let shell = |d: f32, points: &[(f32, f32, f32)], ca: C, cb: C| {
        let mut mesh = Mesh::default();
        for (i, &(y, l, r)) in points.iter().enumerate() {
            let t = (y / 215.).clamp(0., 1.);
            let c = ca.lerp_to_gamma(cb, t);
            for (x, shade) in [
                (l, c.gamma_multiply(0.78)),
                (l + 2., c),
                (l + (r - l) * 0.75, c),
                (r - 3., c.gamma_multiply(0.86)),
                (r, c.gamma_multiply(0.63)),
            ] {
                mesh.colored_vertex(at(d * x, y), shade)
            }
            if i > 0 {
                let j = (i as u32 - 1) * 5;
                for n in j..j + 4 {
                    mesh.add_triangle(n, n + 1, n + 5);
                    mesh.add_triangle(n + 1, n + 6, n + 5)
                }
            }
        }
        p.add(Shape::mesh(mesh));
    };
    for (i, d) in [-1., 1.].into_iter().enumerate() {
        let v = s[if i == 0 { "lt" } else { "rt" }].as_f64().unwrap_or(0.) as f32 / 255.;
        round(
            102. * d,
            18. + v * 6.,
            52.,
            25.,
            10.,
            charcoal.lerp_to_gamma(rgb, v),
        );
        round(
            105. * d,
            26.,
            62.,
            21.,
            10.,
            if key(1) & (1 << i) != 0 { rgb } else { black },
        );
    }
    round(0., 86., 254., 131., 39., black);
    round(0., 85., 250., 126., 38., gray(31));
    for d in [-1., 1.] {
        shell(
            d,
            &[
                (20., 77., 109.),
                (24., 72., 125.),
                (34., 67., 139.),
                (55., 66., 151.),
                (80., 65., 159.),
                (110., 70., 168.),
                (141., 88., 174.),
                (170., 110., 177.),
                (190., 124., 176.),
                (200., 133., 172.),
                (207., 142., 166.),
                (210., 150., 158.),
            ],
            gray(63),
            black,
        );
        shell(
            d,
            &[
                (18., 66., 106.),
                (20., 67., 116.),
                (25., 68., 127.),
                (34., 70., 138.),
                (49., 73., 147.),
                (74., 76., 156.),
                (92., 74., 162.),
                (109., 84., 167.),
                (130., 98., 172.),
                (157., 114., 176.),
                (177., 125., 177.),
                (195., 137., 175.),
                (205., 146., 171.),
                (209., 153., 165.),
                (210., 157., 162.),
            ],
            C::from_rgb(251, 250, 255),
            C::from_rgb(157, 155, 179),
        );
        line(
            &[
                (68. * d, 19.),
                (110. * d, 20.),
                (127. * d, 26.),
                (138. * d, 35.),
                (147. * d, 50.),
            ],
            1.3,
            C::WHITE,
        );
        let pts = [(69. * d, 24.), (60. * d, 75.), (55. * d, 80.)];
        for k in [10., 6., 3.] {
            line(&pts, k, glow(if k > 3. { 42 } else { 235 }))
        }
    }
    poly(
        &[
            (-66., 21.),
            (66., 21.),
            (56., 73.),
            (50., 78.),
            (-50., 78.),
            (-56., 73.),
        ],
        if key(2) & 2 != 0 { rgb } else { pearl },
    );
    line(&[(-64., 22.), (64., 22.)], 1.5, C::WHITE);
    let centers = touch_markers(p, s).map(|marker| marker.map(|marker| {
        let pos = home_touch_position(marker);
        at(pos.x, pos.y)
    }));
    draw_touch_markers(p, centers, 5. * scale);
    // Five little white player LEDs directly beneath the touchpad.
    // No readback is available in game-managed mode, so preview only manual selection.
    if let Some(players) = players {
        for i in 0..5 {
            let x = (i as f32 - 2.) * 4.2;
            round(x, 81., 2.4, 2., 0.8,
                if players & (1 << i) != 0 { C::WHITE } else { gray(53) });
        }
    }
    for i in 0..4 {
        for j in 0..(7 - i) {
            disk(
                (j as f32 - (6 - i) as f32 / 2.) * 5.,
                86. + i as f32 * 4.,
                1.05,
                gray(8),
            )
        }
    }
    for (i, d) in [-1., 1.].into_iter().enumerate() {
        round(
            d * 80.,
            39.,
            6.,
            16.,
            3.,
            if key(1) & (16 << i) != 0 {
                rgb
            } else {
                gray(54)
            },
        );
        let x = 52. * d;
        disk(x, 126., 34., black);
        ring(x, 126., 30., 1.4, gray(67));
        let axis = |j| (s["axes"][j].as_f64().unwrap_or(128.) as f32 - 128.) / 128. * 10.;
        let (xx, yy) = (x + axis(i * 2usize), 124. + axis(i * 2 + 1));
        disk(xx, yy + 3., 23., gray(9));
        disk(xx, yy, 22., gray(52));
        ring(xx, yy, 21., 1., gray(87));
        disk(xx, yy, 18., gray(29));
        ring(
            xx,
            yy,
            17.,
            1.5,
            if key(1) & (64 << i) != 0 {
                rgb
            } else {
                gray(58)
            },
        );
    }
    let mask = dpad_mask(key(0));
    for (i, (dx, dy)) in [(0., -1.), (1., 0.), (0., 1.), (-1., 0.)]
        .into_iter()
        .enumerate()
    {
        let active = mask & (1 << i) != 0;
        let outline = dpad_outline(i);
        let face = if active { rgb.lerp_to_gamma(pearl, 0.22) } else { pearl.lerp_to_gamma(gray(142), 0.20) };
        // Recess shadow and a shallow offset bevel read as real separate caps.
        p.add(Shape::convex_polygon(
            outline.iter().map(|q| at(-113.+q.x, 74.2+q.y)).collect(),
            gray(90),
            Stroke::new(0.65 * scale, gray(104)),
        ));
        p.add(Shape::convex_polygon(
            outline.iter().map(|q| at(-113.+q.x, 72.6+q.y)).collect(),
            face,
            Stroke::new(0.75 * scale, face.lerp_to_gamma(gray(90), 0.45)),
        ));
        // Low-contrast embossed directional triangle, rotated with each cap.
        let arrow = [vec2(-2.5,-18.1),vec2(0.,-20.8),vec2(2.5,-18.1)]
            .map(|q| dpad_rotate(i, q));
        p.add(Shape::convex_polygon(
            arrow.map(|q| at(-113.+q.x, 72.6+q.y)).to_vec(),
            if active { gray(57) } else { gray(165) },
            Stroke::NONE,
        ));
        let x = 113. + dx * 21.;
        let y = 73. + dy * 21.;
        let hit = key(0) & [128, 64, 32, 16][i] != 0;
        disk(x, y + 1., 10.8, gray(99));
        disk(x, y, 10., if hit { rgb } else { pearl });
        ring(x, y, 9.2, 0.9, C::WHITE);
        let ink = if hit { black } else { gray(100) };
        match i {
            0 => line(
                &[(x, y - 5.), (x + 5., y + 4.), (x - 5., y + 4.), (x, y - 5.)],
                1.4,
                ink,
            ),
            1 => ring(x, y, 5., 1.5, ink),
            2 => {
                line(&[(x - 4., y - 4.), (x + 4., y + 4.)], 1.6, ink);
                line(&[(x - 4., y + 4.), (x + 4., y - 4.)], 1.6, ink)
            }
            _ => {
                p.rect_stroke(
                    rect(x, y, 9., 9.),
                    1.,
                    Stroke::new(1.4 * scale, ink),
                    StrokeKind::Middle,
                );
            }
        }
    }
    let ps = if key(2) & 1 != 0 { rgb } else { pearl };
    poly(&[(-3., 107.), (0.7, 108.2), (0.7, 126.), (-3., 124.7)], ps);
    line(
        &[
            (-2., 108.6),
            (2., 110.),
            (4.7, 111.4),
            (5.7, 113.2),
            (5.7, 115.8),
            (4.5, 116.8),
            (3., 116.3),
            (3., 112.5),
        ],
        2.15,
        ps,
    );
    line(
        &[
            (-4.5, 117.),
            (-10., 119.),
            (-11., 120.2),
            (-9., 121.2),
            (-6.8, 121.3),
            (-4.6, 120.6),
        ],
        1.8,
        ps,
    );
    line(
        &[
            (2.4, 120.),
            (6.8, 118.7),
            (10., 119.),
            (11., 120.),
            (10., 121.),
            (2.4, 123.8),
        ],
        1.9,
        ps,
    );
    round(
        0.,
        134.,
        18.,
        5.,
        2.,
        if key(2) & 4 != 0 { C::GOLD } else { gray(78) },
    );
}

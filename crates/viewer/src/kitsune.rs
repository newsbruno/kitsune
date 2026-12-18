//! The kitsune: the application's mark, alive. Its outline is traced from the logo (`kitsune.json`: a mask
//! with seven tails, two eyes and a nose) and moved by a small rig, one pivot and centre line per tail, so
//! the tails sway while it rests and bounce in a wave while it thinks; then the pupils appear and glance from
//! side to side. Nothing here is world state: it is the window's own, like the caret.
use super::*;

/// The traced outline is drawn in a square this many units across.
const BOX: f64 = 1254.0;
/// How far a tail turns at its tip, in radians: at rest, and thinking.
const SWAY: f64 = 0.042;
const WAVE: f64 = 0.062;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Mood {
    Still,
    Idle,
    Thinking,
}

struct Tail {
    pivot: (f64, f64),
    side: f64,
    order: f64,
    rate: f64,
    offset: f64,
    /// Shorter tails turn further, so every tip travels about as far.
    reach: f64,
}

/// One point's tie to one tail: how much of that tail's turn it takes, how far along the tail it lies, and
/// where it is from the pivot.
struct Tie {
    tail: usize,
    weight: f64,
    along: f64,
    eased: f64,
    rx: f64,
    ry: f64,
}

struct Outline {
    points: Vec<f64>,
    /// b'C' for a curve (three points), b'L' for a line (one).
    kinds: Vec<u8>,
    ties: Vec<Vec<Tie>>,
}

struct Eye {
    ring: BezPath,
    hole: BezPath,
    centre: Point,
    tilt: f64,
}

struct Rig {
    body: Vec<Outline>,
    eyes: Vec<Eye>,
    nose: BezPath,
    tails: Vec<Tail>,
}

fn path_of(points: &[f64], kinds: &[u8]) -> BezPath {
    let mut path = BezPath::new();
    if points.len() < 2 {
        return path;
    }
    path.move_to((points[0], points[1]));
    let mut i = 2;
    for kind in kinds {
        if *kind == b'C' && i + 5 < points.len() {
            path.curve_to((points[i], points[i + 1]), (points[i + 2], points[i + 3]), (points[i + 4], points[i + 5]));
            i += 6;
        } else if i + 1 < points.len() {
            path.line_to((points[i], points[i + 1]));
            i += 2;
        }
    }
    path.close_path();
    path
}

fn distance(x: f64, y: f64, a: (f64, f64), b: (f64, f64)) -> f64 {
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let u = (((x - a.0) * vx + (y - a.1) * vy) / (vx * vx + vy * vy).max(1e-9)).clamp(0.0, 1.0);
    (x - a.0 - u * vx).hypot(y - a.1 - u * vy)
}

fn rig() -> &'static Rig {
    static RIG: std::sync::OnceLock<Rig> = std::sync::OnceLock::new();
    RIG.get_or_init(|| {
        let data: J = serde_json::from_str(include_str!("kitsune.json")).unwrap_or(J::Null);
        let numbers = |v: &J| v.as_array().map(|a| a.iter().filter_map(J::as_f64).collect::<Vec<f64>>()).unwrap_or_default();
        let parts = |name: &str| data[name].as_array().cloned().unwrap_or_default();
        // each tail: where it turns from, then the line down its middle; the left three mirrored to the right
        let mirror = |l: &[(f64, f64)]| l.iter().map(|(x, y)| (BOX - 2.0 - x, *y)).collect::<Vec<_>>();
        let l1 = vec![(590., 790.), (590., 780.), (540., 690.), (450., 580.), (380., 460.), (400., 350.), (400., 230.), (350., 155.)];
        let l2 = vec![(350., 690.), (350., 680.), (290., 620.), (240., 520.), (250., 430.), (215., 350.), (135., 308.)];
        let l3 = vec![(350., 845.), (350., 840.), (260., 810.), (190., 740.), (160., 650.), (110., 600.), (25., 585.)];
        let l0 = vec![(626., 800.), (626., 790.), (626., 600.), (626., 400.), (626., 200.), (626., 20.)];
        let lines: Vec<(Vec<(f64, f64)>, f64)> = vec![(l3.clone(), -1.), (l2.clone(), -1.), (l1.clone(), -1.), (l0, 0.), (mirror(&l1), 1.), (mirror(&l2), 1.), (mirror(&l3), 1.)];
        let lengths: Vec<f64> = lines.iter().map(|(l, _)| (l[l.len() - 1].0 - l[0].0).hypot(l[l.len() - 1].1 - l[0].1)).collect();
        let tails: Vec<Tail> = lines.iter().enumerate().map(|(i, (l, side))| Tail {
            pivot: l[0], side: *side, order: i as f64, rate: 1.0 + 0.13 * (i as f64 * 2.4 + 1.0).sin(), offset: i as f64 * 1.9, reach: (520.0 / lengths[i]).sqrt(),
        }).collect();
        let body = parts("main").iter().map(|part| {
            let points = numbers(&part["p"]);
            let kinds = part["c"].as_str().unwrap_or("").as_bytes().to_vec();
            let follows = part["f"].as_str().unwrap_or("").as_bytes().to_vec();
            let ties = (0..points.len() / 2).map(|k| {
                let follow = follows.get(k).map_or(0.0, |c| c.saturating_sub(b'0') as f64 / 9.0);
                if follow <= 0.0 {
                    return vec![];
                }
                let (x, y) = (points[2 * k], points[2 * k + 1]);
                let near: Vec<f64> = lines.iter().map(|(l, _)| {
                    let d = l[1..].windows(2).map(|s| distance(x, y, s[0], s[1])).fold(f64::INFINITY, f64::min);
                    (d + 25.0).powi(-3)
                }).collect();
                let sum: f64 = near.iter().sum();
                near.iter().enumerate().filter(|(_, n)| **n / sum >= 0.03).map(|(i, n)| {
                    let (rx, ry) = (x - tails[i].pivot.0, y - tails[i].pivot.1);
                    let along = (rx.hypot(ry) / lengths[i]).min(1.1);
                    Tie { tail: i, weight: n / sum * follow, along, eased: along.powf(1.3), rx, ry }
                }).collect()
            }).collect();
            Outline { points, kinds, ties }
        }).collect();
        let eyes = [("eyeL", 32.0f64), ("eyeR", -32.0)].iter().map(|(name, tilt)| {
            let shapes = parts(name);
            let mut ring = BezPath::new();
            let mut hole: Option<(f64, Vec<f64>, Vec<u8>)> = None;
            for s in &shapes {
                let (points, kinds) = (numbers(&s["p"]), s["c"].as_str().unwrap_or("").as_bytes().to_vec());
                ring.extend(path_of(&points, &kinds).elements().iter().copied());
                let width = s["w"].as_f64().unwrap_or(0.0);
                if hole.as_ref().is_none_or(|h| width < h.0) {
                    hole = Some((width, points, kinds));
                }
            }
            let hole = hole.map(|h| path_of(&h.1, &h.2)).unwrap_or_default();
            Eye { centre: hole.bounding_box().center(), ring, hole, tilt: tilt.to_radians() }
        }).collect();
        let mut nose = BezPath::new();
        for s in parts("nose") {
            nose.extend(path_of(&numbers(&s["p"]), s["c"].as_str().unwrap_or("").as_bytes()).elements().iter().copied());
        }
        Rig { body, eyes, nose, tails }
    })
}

/// The kitsune's own clock: how much it is swaying and thinking, where each wave is, when it next blinks.
pub(super) struct Fox {
    idle: f64,
    think: f64,
    sway_at: f64,
    wave_at: f64,
    clock: f64,
    blink: Option<f64>,
    next_blink: f64,
    pupils: f64,
    mood: Mood,
    seed: u64,
    scratch: Vec<f64>,
}

impl Default for Fox {
    fn default() -> Self {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.subsec_nanos() as u64 | 1);
        Fox { idle: 0.0, think: 0.0, sway_at: 0.0, wave_at: 0.0, clock: 0.0, blink: None, next_blink: 1.5, pupils: 0.0, mood: Mood::Still, seed, scratch: vec![] }
    }
}

impl Fox {
    fn chance(&mut self) -> f64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed % 10_000) as f64 / 10_000.0
    }

    /// Moves the clock on by `dt` seconds toward a mood. True while anything is still moving, so the window
    /// knows whether another frame is worth drawing.
    pub(super) fn step(&mut self, dt: f64, mood: Mood) -> bool {
        let dt = dt.clamp(0.0, 0.05);
        self.mood = mood;
        let (idle, think) = match mood { Mood::Still => (0.0, 0.0), Mood::Idle => (1.0, 0.0), Mood::Thinking => (0.25, 1.0) };
        let ease = 1.0 - (-dt * 3.2).exp();
        self.idle += (idle - self.idle) * ease;
        self.think += (think - self.think) * ease;
        self.sway_at += dt * 1.15;
        self.wave_at += dt * (2.2 + 1.6 * self.think);
        self.clock += dt;
        if mood != Mood::Still && self.blink.is_none() && self.clock > self.next_blink {
            self.blink = Some(self.clock);
            let (a, b) = (self.chance(), self.chance());
            self.next_blink = self.clock + 2.4 + a * 3.6 + if b < 0.2 { -2.1 } else { 0.0 };
        }
        if self.blink.is_some_and(|b| self.clock - b >= 0.26) {
            self.blink = None;
        }
        self.pupils += (if mood == Mood::Thinking { 1.0 } else { 0.0 } - self.pupils) * (1.0 - (-dt * 5.0).exp());
        mood != Mood::Still || self.idle > 0.002 || self.think > 0.002 || self.pupils > 0.02 || self.blink.is_some()
    }

    /// Draws it centred on `at`, `size` across, in one colour.
    pub(super) fn draw(&mut self, out: &mut Vec<Cmd>, at: Point, size: f64, color: Rgba) {
        let rig = rig();
        let place = Affine::translate((at.x - size / 2.0, at.y - size / 2.0)) * Affine::scale(size / BOX);
        let ink = || Some(Paint::Solid(color));
        let moving = self.idle > 0.002 || self.think > 0.002;
        let mut body = BezPath::new();
        for part in &rig.body {
            if !moving {
                body.extend(path_of(&part.points, &part.kinds).elements().iter().copied());
                continue;
            }
            self.scratch.clear();
            self.scratch.extend_from_slice(&part.points);
            for (k, ties) in part.ties.iter().enumerate() {
                let (mut dx, mut dy) = (0.0, 0.0);
                for t in ties {
                    let tail = &rig.tails[t.tail];
                    let (sway, wave) = (self.sway_at * tail.rate + tail.offset, self.wave_at - tail.order * 0.8);
                    let side = if tail.side == 0.0 { 0.5 } else { tail.side };
                    let turn = t.eased * tail.reach * (self.idle * SWAY * (side * (sway - 1.2 * t.along).sin() + 0.4 * (0.55 * self.sway_at - t.along).sin()) + self.think * WAVE * (wave - 2.1 * t.along).sin());
                    let stretch = 1.0 + t.along * (self.idle * 0.012 * (sway + 1.0).sin() + self.think * 0.034 * (wave - 1.1 - t.along).sin());
                    let (c, s) = (turn.cos(), turn.sin());
                    dx += t.weight * ((t.rx * c - t.ry * s) * stretch - t.rx);
                    dy += t.weight * ((t.rx * s + t.ry * c) * stretch - t.ry);
                }
                self.scratch[2 * k] += dx;
                self.scratch[2 * k + 1] += dy;
            }
            body.extend(path_of(&self.scratch, &part.kinds).elements().iter().copied());
        }
        out.push(shape(place * body, ink(), None));
        out.push(shape(place * rig.nose.clone(), ink(), None));
        // the eyes: a blink closes them along their own slant; thinking, the pupils show and look about
        let mut lid = match self.blink {
            Some(b) => 1.0 - 0.93 * (std::f64::consts::PI * ((self.clock - b) / 0.26).clamp(0.0, 1.0)).sin().powi(2),
            None => 1.0,
        };
        lid *= 1.0 - 0.14 * self.pupils;
        let gaze = (2.6 * (self.wave_at * 0.36).sin()).tanh() / 0.99;
        let (ox, oy) = (21.0 * gaze, -7.0 + 3.0 * (self.wave_at * 0.9).sin() - 4.0 * gaze.abs());
        for eye in &rig.eyes {
            let c = eye.centre.to_vec2();
            let blink = place * Affine::translate(c) * Affine::rotate(eye.tilt) * Affine::scale_non_uniform(1.0, lid) * Affine::rotate(-eye.tilt) * Affine::translate(-c);
            out.push(shape(blink * eye.ring.clone(), ink(), None));
            if self.pupils > 0.02 && size >= 40.0 {
                out.push(Cmd::PushClip(blink * eye.hole.clone()));
                out.push(shape(blink * Circle::new((eye.centre.x + ox * self.pupils, eye.centre.y + oy * self.pupils), 27.0 * self.pupils).to_path(0.5), ink(), None));
                out.push(Cmd::PopClip);
            }
        }
    }
}

/// The orbits of the opening screen: a few wide dashed ellipses turning slowly about the kitsune, each at
/// its own pace, drawn as fine lines. `life` fades them in and out as a whole.
pub(super) fn orbits(out: &mut Vec<Cmd>, centre: Point, reach: f64, time: f64, color: Rgba, life: f64, d: f64) {
    // (how wide, how tall, the slant it starts at, how fast it turns)
    let rings = [(1.0, 0.62, 0.0, 0.021), (0.52, 1.0, 0.0, -0.027), (0.74, 1.0, 0.52, 0.034), (0.74, 0.98, -0.52, -0.03), (1.12, 0.36, 0.26, 0.017)];
    for (i, (rx, ry, slant, pace)) in rings.iter().enumerate() {
        let turn = slant + time * pace + 0.05 * (time * 0.11 + i as f64).sin();
        let path = Affine::translate(centre.to_vec2()) * Affine::rotate(turn) * vello::kurbo::Ellipse::new((0.0, 0.0), (rx * reach, ry * reach), 0.0).to_path(0.2);
        let bounds = path.bounding_box().inflate(d, d);
        let strength = life * if i == 4 { 0.16 } else { 0.3 };
        out.push(Cmd::Draw(medium_render::Item { source: String::new(), path, fill: None, stroke: Some((Paint::Solid(alpha(color, strength)), 1.1 * d)), dash: 4.5 * d, bounds }));
    }
}

#[test]
fn the_outline_is_whole_and_rests_where_it_was_traced() {
    let rig = rig();
    assert_eq!((rig.body.len(), rig.eyes.len(), rig.tails.len()), (3, 2, 7));
    assert!(rig.body[0].ties.iter().any(|t| !t.is_empty()), "the tails are tied to the rig");
    let mut fox = Fox::default();
    let mut still = vec![];
    fox.draw(&mut still, Point::new(100.0, 100.0), 200.0, [255; 4]);
    let Cmd::Draw(body) = &still[0] else { panic!("the body is drawn first") };
    let b = body.path.bounding_box();
    assert!(b.x0 >= 0.0 && b.y0 >= 0.0 && b.x1 <= 200.0 && b.y1 <= 200.0 && b.width() > 180.0, "{b:?}");
    // thinking moves the tails, and the pupils come in
    for _ in 0..40 {
        fox.step(0.05, Mood::Thinking);
    }
    let mut moved = vec![];
    fox.draw(&mut moved, Point::new(100.0, 100.0), 200.0, [255; 4]);
    let Cmd::Draw(swayed) = &moved[0] else { panic!() };
    assert_ne!(swayed.path.bounding_box(), b);
    assert!(moved.iter().any(|c| matches!(c, Cmd::PushClip(_))));
    // and it comes to rest again
    for _ in 0..200 {
        fox.step(0.05, Mood::Still);
    }
    assert!(!fox.step(0.05, Mood::Still));
}

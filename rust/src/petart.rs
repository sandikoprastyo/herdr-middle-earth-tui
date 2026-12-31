//! The overlay buddy's drawings: a 3-D puppet of capsules and ellipsoids, posed frame by frame,
//! lit and painted at whatever height is asked for. It faces right. Independent of the SVG
//! sprites, which stay the menu and icon art.

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Anim {
    Crawl,
    Run,
    Squat,
    Look,
    Held,
    Land,
    Startle,
}

impl Anim {
    pub const ALL: [Anim; 7] = [Anim::Crawl, Anim::Run, Anim::Squat, Anim::Look, Anim::Held, Anim::Land, Anim::Startle];

    pub const fn frames(self) -> usize {
        match self {
            Anim::Crawl => 8,
            Anim::Run => 6,
            Anim::Squat | Anim::Look | Anim::Held => 4,
            Anim::Land => 3,
            Anim::Startle => 2,
        }
    }
}

/// The part of the model a picture shows, in model units; the floor is at height 0.
const LEFT: f32 = -56.0;
const BOTTOM: f32 = -8.0;
const SPAN: f32 = 122.0;
const TALL: f32 = 106.0;
/// How far round the camera sees him from the front: 0 head on, 90 pure side.
const SIDE: f32 = 56.0;
const PITCH: f32 = 9.0;
/// A hand or foot slides back this far while on the floor, and for this share of a cycle.
const CRAWL_GAIT: (f32, f32) = (20.0, 0.6);
const RUN_GAIT: (f32, f32) = (30.0, 0.45);

/// The width of a picture `height` pixels tall.
pub fn width_for(height: usize) -> usize {
    (height as f32 * SPAN / TALL).round() as usize
}

/// Picture pixels of one model unit.
pub fn unit(height: usize) -> f64 {
    height as f64 / f64::from(TALL)
}

/// Model units of ground one cycle of a gait covers across the screen, so nothing slides.
pub fn ground(anim: Anim) -> f64 {
    let (stride, stance) = match anim {
        Anim::Run => RUN_GAIT,
        _ => CRAWL_GAIT,
    };
    f64::from(stride / stance * SIDE.to_radians().sin())
}

type V = [f32; 3];
/// Rows of a rotation.
type M = [V; 3];

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: V, k: f32) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn length(a: V) -> f32 {
    dot(a, a).sqrt()
}
fn unit_of(a: V) -> V {
    scale(a, 1.0 / length(a).max(1e-6))
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn lerp(a: V, b: V, t: f32) -> V {
    add(a, scale(sub(b, a), t))
}
fn turned(m: &M, v: V) -> V {
    [dot(m[0], v), dot(m[1], v), dot(m[2], v)]
}
/// The transpose turns back.
fn unturned(m: &M, v: V) -> V {
    add(add(scale(m[0], v[0]), scale(m[1], v[1])), scale(m[2], v[2]))
}
fn product(a: &M, b: &M) -> M {
    let column = |i: usize| [b[0][i], b[1][i], b[2][i]];
    a.map(|row| [dot(row, column(0)), dot(row, column(1)), dot(row, column(2))])
}
fn yawed(degrees: f32) -> M {
    let (s, c) = degrees.to_radians().sin_cos();
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}
/// Positive tips the front down.
fn pitched(degrees: f32) -> M {
    let (s, c) = degrees.to_radians().sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}

const NONE: u8 = 0;
const SKIN: u8 = 1;
const RIBS: u8 = 2;
const EYE: u8 = 3;
const CLOTH: u8 = 4;
const HAIR: u8 = 5;
const LIP: u8 = 6;
const MOUTH: u8 = 7;
const TOOTH: u8 = 8;
const NAIL: u8 = 9;
const EAR: u8 = 10;

enum Prim {
    /// Centre in camera space, radius, stuff.
    Ball(V, f32, u8),
    /// Centre in camera space, rotation from camera to its own axes, radii, stuff.
    Oval(V, M, V, u8),
}

struct Puppet {
    view: M,
    prims: Vec<Prim>,
    /// Where each eye looks, in camera space, for painting iris and pupil.
    gaze: V,
    ribs: (V, M),
}

impl Puppet {
    fn ball(&mut self, at: V, radius: f32, stuff: u8) {
        self.prims.push(Prim::Ball(turned(&self.view, at), radius, stuff));
    }

    fn bone(&mut self, a: V, b: V, from: f32, to: f32, stuff: u8) {
        let step = (0.35 * from.min(to)).max(0.3);
        let count = (length(sub(b, a)) / step).ceil().max(1.0) as usize;
        for i in 0..=count {
            let t = i as f32 / count as f32;
            self.ball(lerp(a, b, t), from + (to - from) * t, stuff);
        }
    }

    /// Bones joined end to end, each point with its thickness.
    fn chain(&mut self, points: &[(V, f32)], stuff: u8) {
        for pair in points.windows(2) {
            self.bone(pair[0].0, pair[1].0, pair[0].1, pair[1].1, stuff);
        }
    }

    /// An ellipsoid whose axes are the columns of `frame`.
    fn oval(&mut self, at: V, frame: &M, radii: V, stuff: u8) {
        let whole = product(&self.view, frame);
        let back = [0, 1, 2].map(|i| [whole[0][i], whole[1][i], whole[2][i]]);
        self.prims.push(Prim::Oval(turned(&self.view, at), back, radii, stuff));
    }
}

/// The middle joint of a limb from `root` to `end`, bent towards `pole`.
fn joint(root: V, end: V, upper: f32, lower: f32, pole: V) -> V {
    let to = sub(end, root);
    let far = length(to).max(1e-3);
    let reach = far.clamp((upper - lower).abs() + 0.1, upper + lower);
    let along = (upper * upper - lower * lower + reach * reach) / (2.0 * reach);
    let off = (upper * upper - along * along).max(0.0).sqrt();
    let dir = scale(to, 1.0 / far);
    let side = unit_of(sub(pole, scale(dir, dot(pole, dir))));
    add(root, add(scale(dir, along), scale(side, off)))
}

/// One frame of the skeleton: x to his left, y up, z ahead. Limbs are [near, far].
#[derive(Clone, Copy)]
struct Pose {
    pelvis: V,
    chest: V,
    shoulders: V,
    head: V,
    /// The head's own turn and tip, on top of the body's.
    face: f32,
    nod: f32,
    hands: [V; 2],
    feet: [V; 2],
    side: f32,
    blink: bool,
    /// 0 as he holds it, 1 wide open.
    gape: f32,
}

/// The camera is on his -x side, so that limb is the near one.
const NEAR: [f32; 2] = [-1.0, 1.0];

/// On all fours, hands planted ahead, knees up. Gollum lurks lower with his head thrust out.
fn stand(mode: usize) -> Pose {
    let low = mode as f32;
    Pose {
        pelvis: [0.0, 33.0 - low * 2.0, -27.0],
        chest: [0.0, 46.0 - low * 3.0, -7.0],
        shoulders: [0.0, 50.0 - low * 4.0, 6.0],
        head: [0.0, 66.0 - low * 11.0, 21.0 + low * 7.0],
        face: -30.0,
        nod: 2.0 - low * 4.0,
        hands: [[-14.0, 4.0, 30.0], [13.0, 4.0, 34.0]],
        feet: [[-17.0, 5.0, -22.0], [17.0, 5.0, -16.0]],
        side: SIDE,
        blink: false,
        gape: 0.0,
    }
}

/// Sat back on his heels, hands on the floor between his knees.
fn squat(mode: usize) -> Pose {
    let low = mode as f32;
    Pose {
        pelvis: [0.0, 20.0, -20.0],
        chest: [0.0, 39.0 - low * 3.0, -9.0],
        shoulders: [0.0, 49.0 - low * 5.0, -2.0],
        head: [0.0, 68.0 - low * 11.0, 8.0 + low * 9.0],
        face: -28.0,
        hands: [[-9.0, 4.0, 17.0], [9.0, 4.0, 20.0]],
        feet: [[-18.0, 5.0, -9.0], [18.0, 5.0, -4.0]],
        ..stand(mode)
    }
}

/// Where a hand or foot is at phase `t` of a gait, around its resting place.
fn step(rest: V, t: f32, (stride, stance): (f32, f32), lift: f32) -> V {
    let t = t.rem_euclid(1.0);
    let (ahead, up) = if t < stance {
        (0.5 - t / stance, 0.0)
    } else {
        let swing = (t - stance) / (1.0 - stance);
        (swing - 0.5, lift * (swing * std::f32::consts::PI).sin())
    };
    [rest[0], rest[1] + up, rest[2] + stride * ahead]
}

fn pose(mode: usize, anim: Anim, frame: usize) -> Pose {
    use std::f32::consts::TAU;
    let t = frame as f32 / anim.frames() as f32;
    let low = mode as f32;
    let shifted = |v: V, up: f32, ahead: f32| [v[0], v[1] + up, v[2] + ahead];
    match anim {
        // Diagonal pairs together.
        Anim::Crawl => {
            let rest = stand(mode);
            let bob = (t * TAU * 2.0).sin();
            Pose {
                pelvis: shifted(rest.pelvis, bob * 1.4, 0.0),
                chest: shifted(rest.chest, -bob, 0.0),
                head: shifted(rest.head, -bob * 1.6, 0.0),
                hands: [step(rest.hands[0], t, CRAWL_GAIT, 11.0), step(rest.hands[1], t + 0.5, CRAWL_GAIT, 11.0)],
                feet: [step(rest.feet[0], t + 0.5, CRAWL_GAIT, 9.0), step(rest.feet[1], t, CRAWL_GAIT, 9.0)],
                ..rest
            }
        }
        // Bounding: both hands reach, then both feet swing up under him.
        Anim::Run => {
            let rest = stand(mode);
            let gather = (t * TAU).cos();
            let air = (t * TAU).sin().max(0.0);
            Pose {
                pelvis: shifted(rest.pelvis, air * 6.0 + gather * 2.0, gather * 3.0),
                chest: shifted(rest.chest, air * 3.0 - gather * 2.0, 0.0),
                shoulders: shifted(rest.shoulders, -gather * 3.0, gather),
                head: shifted(rest.head, -5.0 - gather * 3.0, gather + 3.0),
                face: -36.0,
                hands: [step(rest.hands[0], t, RUN_GAIT, 18.0), step(rest.hands[1], t + 0.12, RUN_GAIT, 18.0)],
                feet: [step(rest.feet[0], t + 0.5, RUN_GAIT, 15.0), step(rest.feet[1], t + 0.62, RUN_GAIT, 15.0)],
                gape: 0.4,
                ..rest
            }
        }
        Anim::Squat => {
            let mut pose = squat(mode);
            if frame == 1 {
                pose.head[1] += 1.6;
                pose.shoulders[1] += 1.2;
                pose.chest[1] += 0.8;
            }
            pose.blink = frame == 3;
            pose
        }
        // Ahead, at you, back over his shoulder, at you again.
        Anim::Look => {
            let mut pose = squat(mode);
            let turn = frame % 4;
            pose.face = [-22.0, -54.0, -112.0, -54.0][turn];
            pose.nod = [2.0, 0.0, -6.0, 0.0][turn];
            pose
        }
        // Dangling by the scruff, limbs kicking.
        Anim::Held => {
            let kick = (t * TAU).sin() * 7.0;
            Pose {
                pelvis: [0.0, 32.0, -6.0],
                chest: [0.0, 49.0, -4.0],
                shoulders: [0.0, 58.0, -2.0],
                head: [0.0, 74.0, 3.0],
                face: -10.0,
                nod: 0.0,
                hands: [[-37.0, 54.0 + kick * 2.0, 8.0], [37.0, 54.0 - kick * 2.0, 8.0]],
                feet: [[-13.0, 7.0 + kick.max(0.0), -2.0 + kick], [13.0, 7.0 + (-kick).max(0.0), -2.0 - kick]],
                side: 26.0,
                blink: false,
                gape: 0.8,
            }
        }
        // Splat, then gathering himself up.
        Anim::Land => {
            let flat = [1.0, 0.55, 0.2][frame % 3];
            let rest = squat(mode);
            let mix = |from: V, to: V| lerp(from, to, flat);
            Pose {
                pelvis: mix(rest.pelvis, [0.0, 14.0, -24.0]),
                chest: mix(rest.chest, [0.0, 18.0, -4.0]),
                shoulders: mix(rest.shoulders, [0.0, 21.0, 8.0]),
                head: mix(rest.head, [0.0, 27.0 - low * 2.0, 27.0]),
                face: -44.0,
                hands: [mix(rest.hands[0], [-24.0, 4.0, 30.0]), mix(rest.hands[1], [24.0, 4.0, 34.0])],
                feet: [mix(rest.feet[0], [-25.0, 5.0, -34.0]), mix(rest.feet[1], [25.0, 5.0, -32.0])],
                blink: frame == 0,
                gape: 0.5,
                ..rest
            }
        }
        // Sméagol cowers behind his hands; Gollum rears up and hisses.
        Anim::Startle => {
            let shake = frame as f32 * 2.0;
            let mut pose = squat(mode);
            pose.face = -42.0;
            pose.gape = 1.0;
            if mode == 0 {
                pose.head = [0.0, 58.0, 2.0 - shake];
                pose.shoulders = [0.0, 42.0, -5.0];
                pose.hands = [[-11.0, 50.0 + shake, 26.0], [11.0, 52.0 - shake, 26.0]];
            } else {
                pose.head = [0.0, 66.0, 10.0 + shake];
                pose.shoulders = [0.0, 51.0, -1.0];
                pose.hands = [[-22.0, 48.0 + shake * 2.0, 27.0], [22.0, 56.0 - shake * 2.0, 25.0]];
            }
            pose
        }
    }
}

/// A repeatable number in -1..1 for a whole number.
fn scatter(seed: u32) -> f32 {
    let mixed = seed.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
    let mixed = (mixed ^ mixed >> 15).wrapping_mul(0x2c1b_3c6d);
    ((mixed ^ mixed >> 16) & 0xffff) as f32 / 32767.5 - 1.0
}

fn build(mode: usize, pose: &Pose) -> Puppet {
    let view = product(&pitched(PITCH), &yawed(pose.side));
    let mut p = Puppet { view, prims: Vec::with_capacity(4096), gaze: [0.0, 0.0, 1.0], ribs: ([0.0; 3], [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]) };
    let Pose { pelvis, chest, shoulders, head, .. } = *pose;

    // The spine gives the rib cage its lean.
    let ahead = unit_of(sub(shoulders, pelvis));
    let across = [1.0, 0.0, 0.0];
    let up = unit_of(cross(ahead, across));
    let body: M = [0, 1, 2].map(|i| [across[i], up[i], ahead[i]]);
    let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

    // Narrow pelvis, pinched waist, then a deep cage of ribs.
    p.oval(pelvis, &identity, [9.0, 8.0, 8.0], SKIN);
    let waist = lerp(pelvis, chest, 0.45);
    p.chain(&[(pelvis, 6.5), (waist, 4.8), (chest, 8.0)], SKIN);
    let cage = add(chest, scale(up, -1.0));
    p.oval(cage, &body, [11.0, 12.5, 15.5], RIBS);
    p.ribs = (turned(&view, cage), product(&view, &body));
    p.oval(shoulders, &identity, [12.5, 7.5, 7.5], SKIN);
    // Knobs along the hunch of the spine.
    for i in 0..10 {
        let t = i as f32 / 9.0;
        let along = lerp(lerp(pelvis, chest, t), lerp(chest, shoulders, t), t);
        p.ball(add(along, scale(up, 5.6 + (t * std::f32::consts::PI).sin() * 4.6)), 2.1, SKIN);
    }

    let neck = add(shoulders, [0.0, 2.0, 2.0]);
    p.bone(neck, add(head, [0.0, -9.0, -6.0]), 4.8, 4.0, SKIN);

    for (limb, side) in NEAR.into_iter().enumerate() {
        // Cords of the neck and collar bones.
        p.bone(add(neck, [side * 3.0, -2.0, 4.0]), add(head, [side * 5.0, -11.0, -3.0]), 1.6, 1.2, SKIN);
        p.bone(add(shoulders, [side * 2.0, -2.0, 7.0]), add(shoulders, [side * 12.0, 3.0, 1.0]), 1.4, 1.6, SKIN);

        // Arm: bony shoulder, thin upper arm, knob of an elbow, long forearm.
        let root = add(shoulders, [side * 13.0, -1.0, 2.0]);
        let hand = pose.hands[limb];
        let elbow = joint(root, hand, 25.0, 26.0, [side * 0.9, 0.05, -0.8]);
        p.ball(root, 5.0, SKIN);
        p.chain(&[(root, 3.8), (elbow, 2.5)], SKIN);
        p.ball(elbow, 3.2, SKIN);
        p.chain(&[(elbow, 3.1), (hand, 2.1)], SKIN);
        // Raised, the fingers follow the forearm; on the floor they splay ahead and grip.
        let raised = hand[1] > 14.0;
        let point = if raised { unit_of(add(unit_of(sub(hand, elbow)), [0.0, 0.3, 0.0])) } else { [0.0, -0.1, 1.0] };
        let palm = add(hand, scale(point, 5.0));
        p.bone(hand, palm, 2.4, 3.6, SKIN);
        for spread in [-5.5, -2.0, 2.0, 5.5_f32] {
            let fan = [side * spread, 0.0, 0.0];
            let base = add(palm, add(scale(fan, 0.55), scale(point, 1.0)));
            let knuckle = add(palm, add(fan, add(scale(point, 7.0 - spread.abs() * 0.25), [0.0, 1.4, 0.0])));
            let mut tip = add(palm, add(scale(fan, 1.35), scale(point, 12.0 - spread.abs() * 0.5)));
            tip[1] -= if raised { 0.0 } else { 2.4 };
            p.chain(&[(base, 1.75), (knuckle, 1.6), (tip, 1.0)], SKIN);
            p.ball(add(tip, [0.0, 0.3, 0.5]), 0.9, NAIL);
        }
        p.chain(&[(hand, 2.2), (add(palm, [-side * 6.5, -0.5, -1.5]), 1.6), (add(palm, [-side * 9.0, -2.0, 3.0]), 1.0)], SKIN);

        // Leg: knee out and up beside the body, shin down to a long flat foot.
        let hip = add(pelvis, [side * 7.0, -1.0, 1.0]);
        let foot = pose.feet[limb];
        let knee = joint(hip, foot, 22.0, 23.0, [side * 0.9, 0.45, 0.8]);
        p.ball(hip, 5.6, SKIN);
        p.chain(&[(hip, 5.2), (knee, 3.1)], SKIN);
        p.ball(knee, 4.0, SKIN);
        p.chain(&[(knee, 3.3), (foot, 2.2)], SKIN);
        p.ball(foot, 2.9, SKIN);
        let ball = add(foot, [side * 3.0, -2.0, 10.0]);
        p.bone(foot, ball, 2.9, 3.4, SKIN);
        for spread in [-4.0, -1.3, 1.4, 4.0_f32] {
            let toe = add(ball, [side * spread * 1.3, -1.6, 8.0 - spread.abs() * 0.4]);
            p.chain(&[(add(ball, [side * spread * 0.6, -0.4, 1.0]), 1.8), (toe, 1.3)], SKIN);
        }
    }

    // A dark rag on a cord round the hips.
    for i in -3..=3_i32 {
        let x = i as f32 * 2.3;
        let top = add(pelvis, [x * 1.4, -1.0, 7.0]);
        let middle = add(pelvis, [x, -11.0, 9.0]);
        let end = add(pelvis, [x * 0.45 + (i % 2) as f32, -23.0 + i.abs() as f32 * 3.0, 8.0]);
        p.chain(&[(top, 2.4), (middle, 2.2), ([end[0], end[1].max(3.0), end[2]], 0.8)], CLOTH);
    }
    for i in 0..24 {
        let ring = |i: i32| {
            let (s, c) = (i as f32 / 24.0 * std::f32::consts::TAU).sin_cos();
            add(pelvis, [9.8 * c, 2.0, 8.6 * s])
        };
        p.bone(ring(i), ring(i + 1), 1.2, 1.2, CLOTH);
    }

    head_of(&mut p, mode, pose);
    p
}

fn head_of(p: &mut Puppet, mode: usize, pose: &Pose) {
    let gollum = mode == 1;
    let frame = product(&yawed(pose.face), &pitched(pose.nod));
    let at = |x: f32, y: f32, z: f32| add(pose.head, turned(&frame, [x, y, z]));
    p.gaze = turned(&p.view, turned(&frame, unit_of([0.0, if gollum { 0.06 } else { 0.02 }, 1.0])));

    // A big bald skull over a narrow chin and sharp cheekbones.
    p.oval(at(0.0, 4.0, -3.0), &frame, [17.0, 16.5, 16.0], SKIN);
    p.oval(at(0.0, -5.0, 3.0), &frame, [11.5, 9.5, 10.0], SKIN);
    p.chain(&[(at(0.0, -11.0, 6.0), 5.0), (at(0.0, -13.0, 9.0), 3.0)], SKIN);
    for s in [-1.0, 1.0_f32] {
        p.ball(at(s * 9.8, -4.2, 8.0), 3.8, SKIN);
        // Eyes: huge glassy balls, set wide.
        let eye = [s * 7.0, 1.2, 11.0];
        let by = |x: f32, y: f32, z: f32| at(eye[0] + x, eye[1] + y, eye[2] + z);
        p.ball(by(0.0, 0.0, 0.0), if gollum { 6.0 } else { 6.8 }, EYE);
        if gollum {
            // Heavy lids drawn down towards the nose: narrowed, sly.
            let (inner, middle, outer) = ([-s * 6.0, 0.5, 4.2], [0.0, 3.1, 5.4], [s * 6.0, 3.9, 3.4]);
            let line = |lift: f32, back: f32| [inner, middle, outer].map(|v| by(v[0], v[1] + lift, v[2] + back));
            let lid = line(0.0, 0.0);
            p.chain(&[(lid[0], 1.5), (lid[1], 1.9), (lid[2], 1.3)], SKIN);
            let brow = line(2.3, -0.3);
            p.chain(&[(brow[0], 1.3), (brow[1], 1.7), (brow[2], 1.1)], SKIN);
            p.chain(&[(by(-s * 5.5, -3.7, 3.6), 1.0), (by(0.0, -4.2, 5.2), 1.3), (by(s * 5.5, -2.2, 3.6), 1.0)], SKIN);
        } else {
            // Brows lifted in the middle: pleading.
            p.chain(&[(by(-s * 4.6, 9.2, 2.0), 0.9), (by(0.0, 8.5, 3.0), 1.4), (by(s * 6.0, 5.4, 0.8), 0.9)], LIP);
            p.chain(&[(by(-s * 6.0, 3.0, 3.8), 0.6), (by(0.0, 6.2, 4.0), 0.9), (by(s * 6.0, 2.6, 2.8), 0.6)], SKIN);
        }
        if pose.blink {
            p.ball(by(0.0, 0.0, 0.5), if gollum { 6.1 } else { 6.9 }, SKIN);
            p.chain(&[(by(-5.0, -0.5, 6.0), 0.7), (by(0.0, -1.5, 7.6), 0.8), (by(5.0, -0.5, 6.0), 0.7)], MOUTH);
        }

        // Ears: big, pointed, standing well out from the skull.
        let lift = if gollum { 12.0 } else { 6.0 };
        p.chain(&[(at(s * 15.0, -1.0, -4.0), 5.4), (at(s * 22.0, 3.0, -5.0), 4.3), (at(s * 30.0, lift, -7.0), 0.9)], SKIN);
        p.chain(&[(at(s * 14.0, -6.0, -3.0), 3.0), (at(s * 20.0, 0.0, -4.0), 3.0)], SKIN);
        p.chain(&[(at(s * 18.0, 0.0, -0.6), 1.3), (at(s * 22.0, 3.0, -1.8), 1.6), (at(s * 26.0, lift - 1.5, -4.8), 0.6)], EAR);
    }

    // A small snub nose.
    p.chain(&[(at(0.0, -1.0, 13.0), 1.5), (at(0.0, -5.2, 15.8), 2.2)], SKIN);
    for s in [-1.0, 1.0_f32] {
        p.ball(at(s * 1.9, -5.9, 14.8), 1.7, SKIN);
        p.ball(at(s * 1.4, -6.7, 15.8), 0.7, MOUTH);
    }

    let gape = pose.gape;
    if gollum {
        // A wide crooked grin with a few teeth.
        let line = [(-8.8, -7.0, 11.2), (-4.6, -10.0, 13.8), (0.0, -10.8, 14.6), (4.6, -9.8, 13.8), (9.0, -6.2, 11.0)].map(|(x, y, z)| at(x, y, z));
        p.chain(&[(line[0], 0.8), (line[1], 2.0 + gape), (line[2], 2.3 + gape * 1.6), (line[3], 1.9 + gape), (line[4], 0.7)], MOUTH);
        p.chain(&[(at(-4.6, -8.2, 14.4), 0.5), (at(0.0, -8.8, 15.4), 0.6), (at(4.6, -8.0, 14.4), 0.5)], LIP);
        for (x, y, z, r) in [(-4.8, -9.4, 15.4, 1.3), (-0.8, -9.9, 16.4, 1.0), (3.8, -11.6 - gape * 1.5, 15.4, 1.2)] {
            p.ball(at(x, y, z), r, TOOTH);
        }
    } else {
        // A small open mouth, turned down, two teeth showing.
        p.chain(&[(at(-5.0, -11.4, 12.4), 0.6), (at(0.0, -9.8 - gape, 14.6), 1.7 + gape * 2.0), (at(5.0, -11.4, 12.4), 0.6)], MOUTH);
        p.chain(&[(at(-4.0, -12.2 - gape * 2.0, 13.0), 0.8), (at(0.0, -12.0 - gape * 3.0, 14.6), 1.1), (at(4.0, -12.2 - gape * 2.0, 13.0), 0.8)], LIP);
        p.ball(at(-1.6, -9.4, 16.0), 0.9, TOOTH);
        p.ball(at(2.2, -9.8, 15.8), 0.8, TOOTH);
    }

    // Long lank hair falling from the sides and back of the scalp, behind the ears.
    for i in 0..34_u32 {
        let s = if i % 2 == 0 { -1.0 } else { 1.0 };
        let around = 0.2 + (i / 2) as f32 / 16.0 * 1.15;
        let back = -10.0 + scatter(i * 7 + 1) * 6.0;
        let root = [s * 15.5 * around.sin(), 4.0 + 15.5 * around.cos(), back];
        // Out over the skull, then straight down, a little wavy.
        let over = [root[0] * 1.45 + s * 2.0, root[1] + 1.0 + scatter(i * 7 + 2) * 2.0, back - 7.0];
        let drop = 30.0 + scatter(i * 7 + 3) * 8.0;
        let end = [s * (13.0 + scatter(i * 7 + 4) * 7.0), root[1] - drop, back - 8.0 + scatter(i * 7 + 5) * 5.0];
        strand(p, &[root, over, end].map(|v| at(v[0], v[1], v[2])), 1.15, scatter(i * 7 + 6));
    }
    // Long locks beside the face, past the chin but short of the ribs.
    for i in 0..10_u32 {
        let s = if i % 2 == 0 { -1.0 } else { 1.0 };
        let n = (i / 2) as f32;
        let root = [s * (13.0 + n * 0.5), 14.0 - n * 2.2, -5.0 - n * 1.6];
        let over = [s * (21.0 + n * 0.8), 9.0 - n * 2.0 + scatter(i * 5 + 40) * 2.0, -6.0 - n * 2.0];
        let end = [s * (15.0 + n * 2.4), -20.0 - scatter(i * 5 + 41) * 4.0, -3.0 - n * 3.5];
        strand(p, &[root, over, end].map(|v| at(v[0], v[1], v[2])), 1.3, scatter(i * 5 + 42));
    }
    // A few thin locks lying back over the crown.
    for (i, x) in [-7.0, -2.5, 2.5, 7.0_f32].into_iter().enumerate() {
        let lean = scatter(i as u32 + 90);
        let points = [[x, 19.5, -1.0], [x * 1.3, 25.0 + lean, -11.0], [x * 2.0, 6.0 + lean * 4.0, -23.0]].map(|v| at(v[0], v[1], v[2]));
        strand(p, &points, 0.8, lean);
    }
}

/// A lock of hair along a curve, thinning to its tip and waved by `wave`.
fn strand(p: &mut Puppet, [root, pull, end]: &[V; 3], thickness: f32, wave: f32) {
    const PIECES: usize = 7;
    let points: [(V, f32); PIECES + 1] = std::array::from_fn(|i| {
        let t = i as f32 / PIECES as f32;
        let mut at = lerp(lerp(*root, *pull, t), lerp(*pull, *end, t), t);
        at[0] += (t * 7.0 + wave * 3.0).sin() * 1.3 * t;
        (at, thickness * (1.0 - 0.6 * t))
    });
    p.chain(&points, HAIR);
}

/// What the rasteriser knows about each sample.
struct Samples {
    width: usize,
    height: usize,
    depth: Vec<f32>,
    normal: Vec<V>,
    stuff: Vec<u8>,
}

/// Samples along a side of a pixel.
const FINE: usize = 3;

fn rasterise(puppet: &Puppet, height: usize) -> Samples {
    let (w, h) = (width_for(height) * FINE, height * FINE);
    let k = h as f32 / TALL;
    let top = BOTTOM + TALL;
    let mut s = Samples { width: w, height: h, depth: vec![f32::MIN; w * h], normal: vec![[0.0; 3]; w * h], stuff: vec![NONE; w * h] };
    let bounds = |c: V, r: f32| {
        let (px, py, pr) = ((c[0] - LEFT) * k, (top - c[1]) * k, r * k);
        ((px - pr).max(0.0) as usize..((px + pr).max(0.0) as usize + 2).min(w), (py - pr).max(0.0) as usize..((py + pr).max(0.0) as usize + 2).min(h))
    };
    for prim in &puppet.prims {
        match *prim {
            Prim::Ball(c, r, stuff) => {
                let (xs, ys) = bounds(c, r);
                for j in ys {
                    let dy = (top - (j as f32 + 0.5) / k - c[1]) / r;
                    for i in xs.clone() {
                        let dx = (LEFT + (i as f32 + 0.5) / k - c[0]) / r;
                        let q = 1.0 - dx * dx - dy * dy;
                        if q <= 0.0 {
                            continue;
                        }
                        let nz = q.sqrt();
                        let at = j * w + i;
                        let z = c[2] + nz * r;
                        if z > s.depth[at] {
                            (s.depth[at], s.normal[at], s.stuff[at]) = (z, [dx, dy, nz], stuff);
                        }
                    }
                }
            }
            Prim::Oval(c, back, radii, stuff) => {
                let (xs, ys) = bounds(c, radii[0].max(radii[1]).max(radii[2]));
                let shrink = |v: V| [v[0] / radii[0], v[1] / radii[1], v[2] / radii[2]];
                let ray = shrink(turned(&back, [0.0, 0.0, 1.0]));
                let a = dot(ray, ray);
                for j in ys {
                    let y = top - (j as f32 + 0.5) / k - c[1];
                    for i in xs.clone() {
                        let x = LEFT + (i as f32 + 0.5) / k - c[0];
                        let origin = shrink(turned(&back, [x, y, -c[2]]));
                        let b = dot(origin, ray);
                        let disc = b * b - a * (dot(origin, origin) - 1.0);
                        if disc <= 0.0 {
                            continue;
                        }
                        let z = (disc.sqrt() - b) / a;
                        let at = j * w + i;
                        if z > s.depth[at] {
                            let surface = add(origin, scale(ray, z));
                            let normal = unit_of(unturned(&back, shrink(surface)));
                            (s.depth[at], s.normal[at], s.stuff[at]) = (z, normal, stuff);
                        }
                    }
                }
            }
        }
    }
    s
}

fn is_skin(stuff: u8) -> bool {
    stuff == SKIN || stuff == RIBS
}

/// Melts the joins between the balls: averages the normals of the same stuff at much the same
/// depth, along rows and then columns.
fn smooth(s: &mut Samples) {
    let (w, h) = (s.width, s.height);
    let reach = FINE as isize;
    for (across, down) in [(1, 0), (0, 1), (1, 0), (0, 1)] {
        let mut out = s.normal.clone();
        for y in 0..h as isize {
            for x in 0..w as isize {
                let at = y as usize * w + x as usize;
                let stuff = s.stuff[at];
                if !(is_skin(stuff) || stuff == CLOTH || stuff == LIP || stuff == EAR) {
                    continue;
                }
                let mut total = [0.0; 3];
                for step in [-reach, -reach / 2 - 1, 0, reach / 2 + 1, reach] {
                    let (nx, ny) = (x + step * across, y + step * down);
                    if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                        continue;
                    }
                    let other = ny as usize * w + nx as usize;
                    let same = s.stuff[other] == stuff || is_skin(stuff) && is_skin(s.stuff[other]);
                    if same && (s.depth[other] - s.depth[at]).abs() < 3.5 {
                        total = add(total, s.normal[other]);
                    }
                }
                out[at] = unit_of(total);
            }
        }
        s.normal = out;
    }
}

/// The mean depth round each sample, `radius` samples each way.
fn blurred(values: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    let pass = |from: &[f32], to: &mut [f32], lines: usize, long: usize, step: usize, stride: usize| {
        for line in 0..lines {
            let get = |i: isize| from[line * stride + i.clamp(0, long as isize - 1) as usize * step];
            let r = radius as isize;
            let mut sum: f32 = (-r..=r).map(get).sum();
            for i in 0..long as isize {
                to[line * stride + i as usize * step] = sum / (2 * radius + 1) as f32;
                sum += get(i + r + 1) - get(i - r);
            }
        }
    };
    let (mut first, mut second) = (vec![0.0; values.len()], vec![0.0; values.len()]);
    pass(values, &mut first, h, w, 1, w);
    pass(&first, &mut second, w, h, w, 1);
    second
}

const COLOURS: [[V; 11]; 2] = {
    const fn all(skin: V, eye: V) -> [V; 11] {
        [[0.0; 3], skin, skin, eye, [54.0, 42.0, 34.0], [88.0, 68.0, 54.0], [152.0, 90.0, 80.0], [56.0, 22.0, 20.0], [222.0, 204.0, 152.0], [146.0, 118.0, 100.0], [180.0, 116.0, 100.0]]
    }
    [all([198.0, 146.0, 120.0], [240.0, 242.0, 240.0]), all([168.0, 138.0, 112.0], [232.0, 230.0, 206.0])]
};

/// Paints a frame `height` pixels tall: premultiplied ARGB rows, `width_for(height)` wide.
pub fn render(mode: usize, anim: Anim, frame: usize, height: usize) -> Vec<u32> {
    let pose = pose(mode, anim, frame);
    let puppet = build(mode, &pose);
    let mut s = rasterise(&puppet, height);
    smooth(&mut s);
    shade(mode, &puppet, &s)
}

fn shade(mode: usize, puppet: &Puppet, s: &Samples) -> Vec<u32> {
    let (w, h) = (s.width, s.height);
    let k = h as f32 / TALL;
    let deepest = s.depth.iter().zip(&s.stuff).filter(|(_, m)| **m != NONE).map(|(d, _)| *d).fold(f32::MAX, f32::min);
    let filled: Vec<f32> = s.depth.iter().zip(&s.stuff).map(|(d, m)| if *m == NONE { deepest } else { *d }).collect();
    // Crevices and overlaps darken: compare each point with the depth round it.
    let tight = blurred(&filled, w, h, (2.0 * k).round().max(1.0) as usize);
    let wide = blurred(&filled, w, h, (6.0 * k).round().max(2.0) as usize);

    let key = unit_of([-0.55, 0.75, 0.55]);
    let fill = unit_of([0.8, 0.1, 0.45]);
    let back = unit_of([0.7, 0.5, -0.45]);
    let half = unit_of(add(key, [0.0, 0.0, 1.0]));
    let lamp = unit_of([-0.32, 0.45, 1.0]);
    let (cage, lean) = puppet.ribs;
    let [iris_at, pupil_at] = if mode == 0 { [0.83, 0.952] } else { [0.855, 0.972] };

    let (out_w, out_h) = (w / FINE, h / FINE);
    let mut sums = vec![[0.0_f32; 4]; out_w * out_h];
    for j in 0..h {
        for i in 0..w {
            let at = j * w + i;
            let stuff = s.stuff[at];
            if stuff == NONE {
                continue;
            }
            let normal = s.normal[at];
            let point = [LEFT + (i as f32 + 0.5) / k, BOTTOM + TALL - (j as f32 + 0.5) / k, s.depth[at]];
            let mut colour = COLOURS[mode][stuff as usize];
            let hollow = 0.55 * ((tight[at] - filled[at]) / 3.0).clamp(0.0, 1.0) + 0.45 * ((wide[at] - filled[at]) / 9.6).clamp(0.0, 1.0);
            let shadowed = 1.0 - 0.52 * hollow;
            let lit = (dot(normal, key) * 0.86 + 0.1).max(0.0);
            let ambient = 0.34 + 0.14 * normal[1];
            let soft = dot(normal, fill).max(0.0) * 0.2;

            if stuff == EYE {
                let towards = dot(normal, puppet.gaze);
                if towards > pupil_at {
                    colour = [14.0, 16.0, 22.0];
                } else if towards > iris_at {
                    let rim = towards < iris_at + 0.035;
                    colour = match (mode, rim) {
                        (0, false) => [84.0, 160.0, 224.0],
                        (0, true) => [30.0, 62.0, 100.0],
                        (_, false) => [184.0, 204.0, 92.0],
                        (_, true) => [70.0, 82.0, 36.0],
                    };
                }
                let wet = (0.64 + 0.42 * (dot(normal, key) + 0.35).clamp(0.0, 1.0)) * (0.74 + 0.26 * shadowed);
                colour = if dot(normal, lamp) > 0.984 { [255.0; 3] } else { scale(colour, wet) };
            } else {
                if is_skin(stuff) {
                    // Blotches, fixed to him rather than to the screen.
                    let (a, b, c) = (point[0] * 0.55, point[1] * 0.55, point[2] * 0.4);
                    let blotch = (a + (b * 1.3).sin() * 1.7).sin() * (b + (c * 1.7).sin() * 1.5).sin();
                    colour = [colour[0] * (1.0 + blotch * 0.09) + blotch.max(0.0) * 12.0, colour[1] * (1.0 + blotch * 0.09) - blotch.max(0.0) * 3.0, colour[2] * (1.0 + blotch * 0.09) - blotch.max(0.0) * 3.0];
                }
                let light = [ambient + lit * 0.98 + soft, ambient * 0.93 + lit * 0.92 + soft, ambient * 0.93 + lit * 0.85 + soft * 1.25];
                colour = [colour[0] * light[0] * shadowed, colour[1] * light[1] * shadowed, colour[2] * light[2] * shadowed];
                if is_skin(stuff) {
                    // Blood under thin skin where light turns to shadow, and a little gloss.
                    let turn = (1.0 - dot(normal, key).abs() * 2.2).clamp(0.0, 1.0) * shadowed;
                    let gloss = dot(normal, half).max(0.0).powi(16) * 22.0;
                    colour = [colour[0] + turn * 16.0 + gloss, colour[1] + turn * 2.0 + gloss, colour[2] + gloss];
                }
            }

            // Ribs: deep furrows curving down the flank, a lit edge on each.
            if stuff == RIBS {
                let local = unturned(&lean, sub(point, cage));
                let flank = ((local[0].abs() - 2.0) / 3.0).clamp(0.0, 1.0) * ((9.0 - local[1]) / 3.0).clamp(0.0, 1.0);
                let along = local[2] + 0.5 * local[1];
                if along > -13.0 && along < 12.0 {
                    let wave = (along / 5.6 * std::f32::consts::TAU).cos();
                    let factor = if wave > 0.15 { 1.0 + 0.2 * wave } else if wave < -0.25 { 0.5 } else { 0.86 };
                    colour = scale(colour, 1.0 + (factor - 1.0) * flank);
                }
            }

            let rim = dot(normal, back).max(0.0).powi(2) * (1.0 - normal[2].clamp(0.0, 1.0));
            colour = add(colour, scale([120.0, 106.0, 92.0], rim));
            // A dark edge where one part passes in front of another, so small sizes still read.
            if stuff != HAIR {
                let near = FINE - 1;
                let edge = [(i.saturating_sub(near), j), ((i + near).min(w - 1), j), (i, j.saturating_sub(near)), (i, (j + near).min(h - 1))]
                    .into_iter()
                    .map(|(x, y)| ((filled[y * w + x] - filled[at] - 4.0) / 4.0).clamp(0.0, 1.0))
                    .fold(0.0, f32::max);
                colour = scale(colour, 1.0 - 0.5 * edge);
            }

            let pixel = &mut sums[j / FINE * out_w + i / FINE];
            for c in 0..3 {
                pixel[c] += colour[c].clamp(0.0, 255.0);
            }
            pixel[3] += 255.0;
        }
    }

    let each = 1.0 / (FINE * FINE) as f32;
    let flat: Vec<[f32; 4]> = sums.iter().map(|p| p.map(|v| v * each)).collect();
    (0..out_w * out_h)
        .map(|at| {
            let (x, y) = (at % out_w, at / out_w);
            let [r, g, b, mut a] = flat[at];
            // A thin dark halo lifts him off light and dark terminals alike.
            let around = [(x.saturating_sub(1), y), ((x + 1).min(out_w - 1), y), (x, y.saturating_sub(1)), (x, (y + 1).min(out_h - 1))];
            let halo = around.into_iter().map(|(x, y)| flat[y * out_w + x][3]).fold(0.0, f32::max) * 0.6;
            a += (halo - a).max(0.0) * (1.0 - a / 255.0);
            u32::from_be_bytes([a as u8, r as u8, g as u8, b as u8])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: usize = 56;

    #[test]
    fn every_frame_is_premultiplied_and_nothing_of_him_is_cut_off() {
        let width = width_for(SMALL);
        for mode in 0..2 {
            for anim in Anim::ALL {
                for frame in 0..anim.frames() {
                    let pixels = render(mode, anim, frame, SMALL);
                    assert_eq!(pixels.len(), width * SMALL);
                    assert!(pixels.iter().all(|p| p.to_be_bytes()[1..].iter().all(|c| *c <= p.to_be_bytes()[0])), "{mode} {anim:?} {frame}");
                    assert!(pixels.iter().any(|p| p >> 24 == 0xff));
                    let edge = |i: usize| i < width || i.is_multiple_of(width) || i % width == width - 1;
                    assert!(pixels.iter().enumerate().all(|(i, p)| !edge(i) || p >> 24 < 200), "{mode} {anim:?} {frame} is cut off");
                }
            }
        }
    }

    #[test]
    fn the_two_look_different_and_every_movement_moves() {
        for anim in Anim::ALL {
            let first = render(0, anim, 0, SMALL);
            assert_ne!(first, render(1, anim, 0, SMALL), "{anim:?}");
            assert!((1..anim.frames()).any(|f| render(0, anim, f, SMALL) != first), "{anim:?}");
        }
    }
}

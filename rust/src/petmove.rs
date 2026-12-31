//! What the overlay buddy does while his feet are on the floor: crawls, runs, squats and looks
//! about. No windows here, so it can be tested.
use crate::petart::{Anim, ground};

/// Seconds of one whole cycle of each gait; the ground it covers comes from the drawings.
const CRAWL_CYCLE: f64 = 1.0;
const RUN_CYCLE: f64 = 0.55;
/// Seconds of each frame of the poses that stay in place.
const SQUAT_FRAME: f64 = 0.35;
/// Breathing, with a blink now and then.
const SQUAT: [usize; 8] = [0, 0, 1, 1, 0, 0, 1, 3];
const LOOK_FRAME: f64 = 0.7;
const LAND_FRAME: f64 = 0.16;
const STARTLE_FRAME: f64 = 0.12;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Doing {
    Squat,
    Look,
    Crawl,
    Run,
    Land,
    Startle,
}

pub struct Mind {
    pub doing: Doing,
    pub facing_left: bool,
    /// Seconds spent at it, and how long it lasts.
    time: f64,
    lasts: f64,
    ground: f64,
}

impl Mind {
    pub fn new() -> Self {
        Mind { doing: Doing::Squat, facing_left: true, time: 0.0, lasts: 3.0, ground: 0.0 }
    }

    pub fn start(&mut self, doing: Doing, lasts: f64) {
        (self.doing, self.time, self.lasts, self.ground) = (doing, 0.0, lasts, 0.0);
    }

    pub fn walking(&self) -> bool {
        matches!(self.doing, Doing::Crawl | Doing::Run)
    }

    pub fn turn(&mut self) {
        self.facing_left = !self.facing_left;
    }

    /// Picks what comes next from `roll`, any random number. Without `walk` he stays where he is.
    fn choose(&mut self, gollum: bool, walk: bool, roll: u64) {
        let span = |low: f64, extra: u64| low + ((roll >> 8) % (extra * 10)) as f64 / 10.0;
        // Gollum scurries more; Sméagol sits and gazes more.
        let run = if gollum { 20 } else { 10 };
        let pick = roll % 100;
        // After standing still he mostly sets off; after a walk he mostly stops.
        let moving = walk && !self.walking() && self.doing != Doing::Land;
        if moving && pick < 75 {
            self.facing_left = (roll >> 32) & 1 == 1;
            if pick < run {
                self.start(Doing::Run, span(1.0, 2));
            } else {
                self.start(Doing::Crawl, span(3.0, 7));
            }
        } else if pick % 3 == 0 {
            self.start(Doing::Look, 4.0 * LOOK_FRAME);
        } else {
            self.start(Doing::Squat, span(2.0, 5));
        }
    }

    /// Lets `passed` seconds go by; returns the model units to move, negative to the left.
    pub fn advance(&mut self, passed: f64, gollum: bool, walk: bool, roll: impl FnOnce() -> u64) -> f64 {
        self.time += passed;
        if self.time >= self.lasts || (!walk && self.walking()) {
            self.choose(gollum, walk, roll());
        }
        let speed = match self.doing {
            Doing::Crawl => ground(Anim::Crawl) / CRAWL_CYCLE,
            Doing::Run => ground(Anim::Run) / RUN_CYCLE,
            _ => return 0.0,
        };
        let moved = speed * passed;
        self.ground += moved;
        if self.facing_left { -moved } else { moved }
    }

    /// The drawing to show now.
    pub fn frame(&self) -> (Anim, usize) {
        let timed = |anim: Anim, each: f64| (anim, (self.time / each) as usize % anim.frames());
        let paced = |anim: Anim| (anim, (self.ground / ground(anim) * anim.frames() as f64) as usize % anim.frames());
        match self.doing {
            Doing::Crawl => paced(Anim::Crawl),
            Doing::Run => paced(Anim::Run),
            Doing::Squat => (Anim::Squat, SQUAT[(self.time / SQUAT_FRAME) as usize % SQUAT.len()]),
            Doing::Look => timed(Anim::Look, LOOK_FRAME),
            Doing::Land => (Anim::Land, ((self.time / LAND_FRAME) as usize).min(Anim::Land.frames() - 1)),
            Doing::Startle => timed(Anim::Startle, STARTLE_FRAME),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_off_after_resting_and_moves_the_way_he_faces() {
        let mut mind = Mind::new();
        // Roll 50: a crawl to the right.
        assert_eq!(mind.advance(0.0, false, true, || 0), 0.0);
        let moved = mind.advance(3.0, false, true, || 50);
        assert!(mind.doing == Doing::Crawl && !mind.facing_left && moved > 0.0);
        mind.turn();
        assert!(mind.advance(0.1, false, true, || 50) < 0.0);
    }

    #[test]
    fn stays_put_with_walking_off() {
        let mut mind = Mind::new();
        mind.start(Doing::Crawl, 100.0);
        for roll in 0..500 {
            assert_eq!(mind.advance(1.0, true, false, || roll), 0.0, "{roll}");
            assert!(!mind.walking());
        }
    }

    #[test]
    fn landing_plays_once_and_holds_still_before_anything_else() {
        let mut mind = Mind::new();
        mind.start(Doing::Land, 0.6);
        assert_eq!(mind.advance(0.5, false, true, || 50), 0.0);
        assert_eq!(mind.frame(), (Anim::Land, 2));
        assert_eq!(mind.advance(0.2, false, true, || 50), 0.0);
        assert!(!mind.walking());
    }
}

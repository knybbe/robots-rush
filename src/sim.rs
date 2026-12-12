//! Pure turn-based BSD `robots` simulation: deterministic PRNG, grid chase,
//! scrap collisions, safe/random teleports, last stand, ghost preview & scoring.

pub const BOARD_W: i32 = 11;
pub const BOARD_H: i32 = 13;

pub const START_SAFE_TELEPORTS: u32 = 3;
pub const MAX_SAFE_TELEPORTS: u32 = 5;

pub const KILL_PTS: u32 = 10;
pub const LAST_STAND_BONUS_PTS: u32 = 10;
pub const BOARD_CLEAR_PTS: u32 = 50;

pub const DIRECTIONS: [(i32, i32, &str); 8] = [
    (0, -1, "N"),
    (1, -1, "NE"),
    (1, 0, "E"),
    (1, 1, "SE"),
    (0, 1, "S"),
    (-1, 1, "SW"),
    (-1, 0, "W"),
    (-1, -1, "NW"),
];

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Pos {
    pub x: i32,
    pub y: i32,
}

pub const fn pos(x: i32, y: i32) -> Pos {
    Pos { x, y }
}

impl Pos {
    pub fn chebyshev(self, other: Pos) -> i32 {
        (self.x - other.x).abs().max((self.y - other.y).abs())
    }

    pub fn step_toward(self, target: Pos) -> Pos {
        Pos {
            x: self.x + (target.x - self.x).signum(),
            y: self.y + (target.y - self.y).signum(),
        }
    }
}

/// Platform-neutral SplitMix32 PRNG (identical on 32-bit wasm32 and 64-bit native).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimRng(u32);

impl SimRng {
    pub fn new(seed: u32) -> Self {
        SimRng(seed.max(1))
    }

    pub fn next_u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9);
        let mut z = self.0;
        z = (z ^ (z >> 16)).wrapping_mul(0x85EB_CA6B);
        z = (z ^ (z >> 13)).wrapping_mul(0xC2B2_AE35);
        z ^ (z >> 16)
    }

    pub fn pick_index(&mut self, len: usize) -> usize {
        if len <= 1 {
            0
        } else {
            (self.next_u32() % (len as u32)) as usize
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Robot {
    pub id: u32,
    pub pos: Pos,
    pub prev: Pos,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunState {
    Playing,
    BoardCleared,
    Caught,
}

impl RunState {
    pub fn as_str(self) -> &'static str {
        match self {
            RunState::Playing => "playing",
            RunState::BoardCleared => "clearing",
            RunState::Caught => "caught",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MoveReject {
    NotPlaying,
    OutOfBounds,
    NotAdjacent,
    IntoScrap,
    OntoRobot,
    NoSafeTeleports,
}

#[derive(Clone, Debug)]
pub struct TurnReport {
    pub player_to: Pos,
    pub kills: u32,
    pub crashes: Vec<Pos>,
    pub crashed_bots: Vec<(Pos, Pos)>,
    pub state: RunState,
    pub unsafe_teleport: bool,
    pub safe_bonus_awarded: bool,
}

#[derive(Clone, Debug, Default)]
pub struct GhostPreview {
    /// `(robot_now, ghost_next)` for every robot if the player waits.
    pub ghosts: Vec<(Pos, Pos)>,
    /// Tiles where >= 2 ghosts collide or a ghost walks into scrap if the player waits.
    pub collisions: Vec<Pos>,
    /// True if waiting on the current tile lets a robot reach the player next turn.
    pub player_deadly: bool,
    /// Adjacent in-bounds playable tiles where stepping would get caught immediately.
    pub deadly_neighbors: Vec<Pos>,
}

pub fn robots_for_board(board: u32, w: i32, h: i32) -> usize {
    let want = 8usize + (board.saturating_sub(1) as usize) * 4;
    let cap = ((w * h) as usize * 2 / 5).max(1);
    want.min(cap).min(((w * h) - 1).max(1) as usize)
}

#[derive(Clone, Debug)]
pub struct Run {
    pub seed: u32,
    rng: SimRng,
    next_id: u32,
    pub w: i32,
    pub h: i32,
    pub board: u32,
    pub boards_cleared: u32,
    pub score: u32,
    pub kills: u32,
    pub last_stand_kills: u32,
    pub turns: u32,
    pub safe_teleports: u32,
    pub unsafe_teleport_flag: bool,
    pub player: Pos,
    pub player_prev: Pos,
    pub robots: Vec<Robot>,
    pub scraps: Vec<Pos>,
    pub state: RunState,
}

/// Resolution of a single robot step toward `target` without mutating `Run`.
struct StepSim {
    survivors: Vec<Robot>,
    new_scraps: Vec<Pos>,
    crashes: Vec<Pos>,
    crashed_bots: Vec<(Pos, Pos)>,
    kills_off_player: u32,
    caught: bool,
}

impl Run {
    pub fn new(seed: u32) -> Self {
        Self::with_size(seed, BOARD_W, BOARD_H)
    }

    pub fn with_size(seed: u32, w: i32, h: i32) -> Self {
        let mut run = Run {
            seed,
            rng: SimRng::new(seed),
            next_id: 1,
            w: w.max(3),
            h: h.max(3),
            board: 1,
            boards_cleared: 0,
            score: 0,
            kills: 0,
            last_stand_kills: 0,
            turns: 0,
            safe_teleports: START_SAFE_TELEPORTS,
            unsafe_teleport_flag: false,
            player: pos(0, 0),
            player_prev: pos(0, 0),
            robots: Vec::new(),
            scraps: Vec::new(),
            state: RunState::Playing,
        };
        run.spawn_board();
        run
    }

    /// Construct a custom board state for deterministic unit tests.
    #[cfg(test)]
    pub fn custom(seed: u32, w: i32, h: i32, player: Pos, robots: &[Pos], scraps: &[Pos]) -> Self {
        let mut next_id = 1;
        let bots = robots
            .iter()
            .map(|&p| {
                let id = next_id;
                next_id += 1;
                Robot { id, pos: p, prev: p }
            })
            .collect();
        Run {
            seed,
            rng: SimRng::new(seed),
            next_id,
            w,
            h,
            board: 1,
            boards_cleared: 0,
            score: 0,
            kills: 0,
            last_stand_kills: 0,
            turns: 0,
            safe_teleports: START_SAFE_TELEPORTS,
            unsafe_teleport_flag: false,
            player,
            player_prev: player,
            robots: bots,
            scraps: scraps.to_vec(),
            state: RunState::Playing,
        }
    }

    pub fn in_bounds(&self, p: Pos) -> bool {
        p.x >= 0 && p.x < self.w && p.y >= 0 && p.y < self.h
    }

    pub fn is_scrap(&self, p: Pos) -> bool {
        self.scraps.contains(&p)
    }

    pub fn is_robot(&self, p: Pos) -> bool {
        self.robots.iter().any(|r| r.pos == p)
    }

    pub fn spawn_board(&mut self) {
        let center = pos(self.w / 2, self.h / 2);
        self.player = center;
        self.player_prev = center;
        self.scraps.clear();
        self.robots.clear();
        self.unsafe_teleport_flag = false;

        let count = robots_for_board(self.board, self.w, self.h);
        let min_dist = if self.board <= 2 { 3 } else { 2 };
        let mut pool: Vec<Pos> = Vec::with_capacity((self.w * self.h) as usize);
        for y in 0..self.h {
            for x in 0..self.w {
                let p = pos(x, y);
                if p.chebyshev(center) >= min_dist {
                    pool.push(p);
                }
            }
        }
        if pool.len() < count {
            pool.clear();
            for y in 0..self.h {
                for x in 0..self.w {
                    let p = pos(x, y);
                    if p != center {
                        pool.push(p);
                    }
                }
            }
        }
        let take = count.min(pool.len());
        for i in 0..take {
            let j = i + self.rng.pick_index(pool.len() - i);
            pool.swap(i, j);
            let p = pool[i];
            let id = self.next_id;
            self.next_id += 1;
            self.robots.push(Robot { id, pos: p, prev: p });
        }
        self.state = RunState::Playing;
    }

    /// Advance from `BoardCleared` to the next board (`board + 1`).
    pub fn advance_board(&mut self) -> bool {
        if self.state != RunState::BoardCleared {
            return false;
        }
        self.board += 1;
        self.spawn_board();
        true
    }

    pub fn can_move_to(&self, target: Pos) -> Result<(), MoveReject> {
        if self.state != RunState::Playing {
            return Err(MoveReject::NotPlaying);
        }
        if !self.in_bounds(target) {
            return Err(MoveReject::OutOfBounds);
        }
        if target.chebyshev(self.player) > 1 {
            return Err(MoveReject::NotAdjacent);
        }
        if target != self.player {
            if self.is_scrap(target) {
                return Err(MoveReject::IntoScrap);
            }
            if self.is_robot(target) {
                return Err(MoveReject::OntoRobot);
            }
        }
        Ok(())
    }

    pub fn step_dir(&mut self, dx: i32, dy: i32) -> Result<TurnReport, MoveReject> {
        let target = pos(self.player.x + dx, self.player.y + dy);
        self.can_move_to(target)?;
        Ok(self.execute_turn(target, false, false))
    }

    #[cfg(test)]
    pub fn step_to(&mut self, target: Pos) -> Result<TurnReport, MoveReject> {
        self.can_move_to(target)?;
        Ok(self.execute_turn(target, false, false))
    }

    pub fn step_wait(&mut self, last_stand: bool) -> Result<TurnReport, MoveReject> {
        if self.state != RunState::Playing {
            return Err(MoveReject::NotPlaying);
        }
        Ok(self.execute_turn(self.player, last_stand, false))
    }

    /// Resolve a full Last Stand loop immediately (for pure simulation & tests).
    #[cfg(test)]
    pub fn run_last_stand(&mut self) -> Result<RunState, MoveReject> {
        if self.state != RunState::Playing {
            return Err(MoveReject::NotPlaying);
        }
        let guard_limit = ((self.w + self.h) * 4).max(16) as u32;
        let mut steps = 0;
        while self.state == RunState::Playing && steps < guard_limit {
            self.step_wait(true)?;
            steps += 1;
        }
        Ok(self.state)
    }

    fn simulate_robots(&self, target: Pos) -> StepSim {
        let moved: Vec<(u32, Pos, Pos)> = self
            .robots
            .iter()
            .map(|r| (r.id, r.pos, r.pos.step_toward(target)))
            .collect();

        let mut survivors = Vec::with_capacity(moved.len());
        let mut new_scraps = self.scraps.clone();
        let mut crashes = Vec::new();
        let mut crashed_bots = Vec::new();
        let mut kills_off_player = 0u32;
        let mut caught = false;

        for &(id, from, dest) in &moved {
            if dest == target {
                caught = true;
            }
            let already_scrap = self.scraps.contains(&dest);
            let same_dest_count = moved.iter().filter(|&&(_, _, d)| d == dest).count();
            if already_scrap || same_dest_count >= 2 {
                crashed_bots.push((from, dest));
                if dest != target {
                    kills_off_player += 1;
                }
                if !crashes.contains(&dest) {
                    crashes.push(dest);
                }
                if !new_scraps.contains(&dest) && dest != target {
                    new_scraps.push(dest);
                }
            } else {
                survivors.push(Robot { id, pos: dest, prev: from });
            }
        }

        StepSim {
            survivors,
            new_scraps,
            crashes,
            crashed_bots,
            kills_off_player,
            caught,
        }
    }

    fn empty_tiles(&self) -> Vec<Pos> {
        let mut out = Vec::new();
        for y in 0..self.h {
            for x in 0..self.w {
                let p = pos(x, y);
                if p != self.player && !self.is_scrap(p) && !self.is_robot(p) {
                    out.push(p);
                }
            }
        }
        if out.is_empty() {
            out.push(self.player);
        }
        out
    }

    /// True if standing at `p` against `bots` and `scraps` has at least one
    /// non-fatal move (or wait) on the subsequent turn.
    fn has_escape_move(&self, p: Pos, bots: &[Robot], scraps: &[Pos]) -> bool {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let q = pos(p.x + dx, p.y + dy);
                if !self.in_bounds(q) {
                    continue;
                }
                if q != p && (scraps.contains(&q) || bots.iter().any(|r| r.pos == q)) {
                    continue;
                }
                let fatal = bots.iter().any(|r| r.pos.step_toward(q) == q);
                if !fatal {
                    return true;
                }
            }
        }
        false
    }

    pub fn safe_teleport(&mut self) -> Result<TurnReport, MoveReject> {
        if self.state != RunState::Playing {
            return Err(MoveReject::NotPlaying);
        }
        if self.safe_teleports == 0 {
            return Err(MoveReject::NoSafeTeleports);
        }
        self.safe_teleports -= 1;

        let empty = self.empty_tiles();
        let mut tier1 = Vec::new(); // Survives teleport AND no surviving robot is adjacent afterwards.
        let mut tier2 = Vec::new(); // Survives teleport (not adjacent-reachable) AND has a safe escape next turn.
        let mut tier3 = Vec::new(); // Survives teleport (not adjacent-reachable).

        for &cand in &empty {
            let sim = self.simulate_robots(cand);
            if sim.caught {
                continue;
            }
            if sim.survivors.iter().all(|r| r.pos.chebyshev(cand) > 1) {
                tier1.push(cand);
            } else if self.has_escape_move(cand, &sim.survivors, &sim.new_scraps) {
                tier2.push(cand);
            } else {
                tier3.push(cand);
            }
        }

        let (dest, unsafe_fallback) = if !tier1.is_empty() {
            (tier1[self.rng.pick_index(tier1.len())], false)
        } else if !tier2.is_empty() {
            (tier2[self.rng.pick_index(tier2.len())], true)
        } else if !tier3.is_empty() {
            (tier3[self.rng.pick_index(tier3.len())], true)
        } else {
            (empty[self.rng.pick_index(empty.len())], true)
        };

        Ok(self.execute_turn(dest, false, unsafe_fallback))
    }

    pub fn random_teleport(&mut self) -> Result<TurnReport, MoveReject> {
        if self.state != RunState::Playing {
            return Err(MoveReject::NotPlaying);
        }
        let empty = self.empty_tiles();
        let dest = empty[self.rng.pick_index(empty.len())];
        Ok(self.execute_turn(dest, false, false))
    }

    fn execute_turn(&mut self, new_player: Pos, last_stand: bool, unsafe_teleport: bool) -> TurnReport {
        let player_from = self.player;
        self.player_prev = player_from;
        self.player = new_player;
        self.turns += 1;
        self.unsafe_teleport_flag = unsafe_teleport;

        let sim = self.simulate_robots(new_player);
        self.robots = sim.survivors;
        self.scraps = sim.new_scraps;

        let kills = sim.kills_off_player;
        if kills > 0 {
            self.kills += kills;
            self.score += kills * KILL_PTS;
            if last_stand {
                self.last_stand_kills += kills;
                self.score += kills * LAST_STAND_BONUS_PTS;
            }
        }

        let mut safe_bonus_awarded = false;
        if sim.caught {
            self.state = RunState::Caught;
        } else if self.robots.is_empty() {
            self.state = RunState::BoardCleared;
            self.boards_cleared += 1;
            self.score += BOARD_CLEAR_PTS;
            if self.boards_cleared.is_multiple_of(3) && self.safe_teleports < MAX_SAFE_TELEPORTS {
                self.safe_teleports += 1;
                safe_bonus_awarded = true;
            }
        } else {
            self.state = RunState::Playing;
        }

        TurnReport {
            player_to: new_player,
            kills,
            crashes: sim.crashes,
            crashed_bots: sim.crashed_bots,
            state: self.state,
            unsafe_teleport,
            safe_bonus_awarded,
        }
    }

    /// Compute ghost preview for "if you stay" (wait) plus deadly adjacent tiles.
    pub fn ghost_preview(&self) -> GhostPreview {
        if self.state != RunState::Playing {
            return GhostPreview::default();
        }
        let stay = self.simulate_robots(self.player);
        let ghosts: Vec<(Pos, Pos)> = self
            .robots
            .iter()
            .map(|r| (r.pos, r.pos.step_toward(self.player)))
            .collect();

        let mut deadly_neighbors = Vec::new();
        for &(dx, dy, _) in &DIRECTIONS {
            let p = pos(self.player.x + dx, self.player.y + dy);
            if self.can_move_to(p).is_ok() && self.simulate_robots(p).caught {
                deadly_neighbors.push(p);
            }
        }

        GhostPreview {
            ghosts,
            collisions: stay.crashes,
            player_deadly: stay.caught,
            deadly_neighbors,
        }
    }

    /// Compact layout signature for determinism checks.
    pub fn board_hash(&self) -> u32 {
        let mut h: u32 = 0x811C_9DC5;
        let mut mix = |v: i32| {
            for b in v.to_le_bytes() {
                h ^= b as u32;
                h = h.wrapping_mul(0x0100_0193);
            }
        };
        mix(self.w);
        mix(self.h);
        mix(self.player.x);
        mix(self.player.y);
        for r in &self.robots {
            mix(r.pos.x);
            mix(r.pos.y);
        }
        for s in &self.scraps {
            mix(s.x);
            mix(s.y);
        }
        h
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daily::date_seed;

    #[test]
    fn movement_toward_player_including_diagonals_and_blocked_tiles() {
        let mut run = Run::custom(
            1,
            11,
            13,
            pos(5, 6),
            &[pos(2, 3), pos(5, 2), pos(8, 6), pos(9, 10)],
            &[pos(5, 5)],
        );
        // Player cannot step onto scrap or onto a robot or non-adjacent tile.
        assert_eq!(run.step_to(pos(5, 5)).unwrap_err(), MoveReject::IntoScrap);
        assert_eq!(run.step_to(pos(5, 4)).unwrap_err(), MoveReject::NotAdjacent);
        assert_eq!(run.step_to(pos(-1, 6)).unwrap_err(), MoveReject::OutOfBounds);

        // Wait at (5, 6): all 4 robots step 1 tile closer (diagonals and cardinals).
        run.step_wait(false).unwrap();
        let positions: Vec<Pos> = run.robots.iter().map(|r| r.pos).collect();
        assert_eq!(positions, vec![pos(3, 4), pos(5, 3), pos(7, 6), pos(8, 9)]);

        // Put a robot adjacent and verify stepping onto it is rejected.
        let mut run2 = Run::custom(1, 9, 9, pos(4, 4), &[pos(5, 4)], &[]);
        assert_eq!(run2.step_dir(1, 0).unwrap_err(), MoveReject::OntoRobot);
    }

    #[test]
    fn collisions_create_scrap_and_chain_into_trailing_robots() {
        // Two lead robots at (3, 4) and (3, 6) converge on (4, 5) when player is at (6, 5);
        // a trailing robot at (1, 5) is right behind them and hits the new scrap next turn.
        let mut run = Run::custom(
            7,
            11,
            11,
            pos(6, 5),
            &[pos(3, 4), pos(3, 6), pos(2, 5)],
            &[],
        );
        // Turn 1: player waits at (6, 5).
        // (3,4) -> (4,5), (3,6) -> (4,5) [COLLIDE -> scrap at (4,5)], (2,5) -> (3,5).
        let rep1 = run.step_wait(false).unwrap();
        assert_eq!(rep1.kills, 2);
        assert_eq!(run.scraps, vec![pos(4, 5)]);
        assert_eq!(run.robots.len(), 1);
        assert_eq!(run.robots[0].pos, pos(3, 5));
        assert_eq!(run.state, RunState::Playing);

        // Turn 2: player waits again; trailing robot (3,5) -> (4,5) crashes into the scrap!
        let rep2 = run.step_wait(false).unwrap();
        assert_eq!(rep2.kills, 1);
        assert!(run.robots.is_empty());
        assert_eq!(run.state, RunState::BoardCleared);
        // 3 normal kills (30) + 1 board clear (50) = 80 pts.
        assert_eq!(run.score, 80);
    }

    #[test]
    fn catch_detection_single_and_double_robot() {
        // Waiting next to a robot catches the player.
        let mut run = Run::custom(1, 9, 9, pos(4, 4), &[pos(5, 5)], &[]);
        assert!(run.ghost_preview().player_deadly);
        let rep = run.step_wait(false).unwrap();
        assert_eq!(rep.state, RunState::Caught);
        assert_eq!(run.state, RunState::Caught);

        // Two robots colliding ON the player's tile still catches the player.
        let mut run2 = Run::custom(1, 9, 9, pos(4, 4), &[pos(3, 4), pos(5, 4)], &[]);
        let rep2 = run2.step_wait(false).unwrap();
        assert_eq!(rep2.state, RunState::Caught);
        assert_eq!(run2.score, 0);
    }

    #[test]
    fn safe_teleport_never_lands_adjacent_reachable_when_possible() {
        // 1. Across 40 seeded boards, safe teleport lands alive with no adjacent robot afterwards.
        for s in 1..=40 {
            let mut run = Run::new(s * 977);
            let rep = run.safe_teleport().unwrap();
            assert_ne!(rep.state, RunState::Caught);
            assert!(!rep.unsafe_teleport);
            assert_eq!(run.safe_teleports, 2);
            for r in &run.robots {
                assert!(
                    r.pos.chebyshev(run.player) > 1,
                    "seed {s}: robot {:?} ended adjacent to player {:?}",
                    r.pos,
                    run.player
                );
            }
        }

        // 2. Tightly rigged 5x5 board where every empty tile EXCEPT (4, 4) is adjacent-reachable
        //    by robots at (1, 1), (1, 3), (3, 1): only (4, 4) is at Chebyshev distance >= 2
        //    from all robots (distance 3 from (1,1), max(3,1)=3 from (1,3), max(1,3)=3 from (3,1) -> wait,
        //    even after step (2,2), (2,4), (4,2) are distance 2 from (4,4)!).
        //    And if we also add a robot at (2, 2), then (4, 4) has distance 2 before step and 1 after step,
        //    while every other free tile near the robots is distance 1 before step: safe_teleport MUST pick
        //    a surviving tile and never be caught!
        let mut rigged = Run::custom(
            42,
            5,
            5,
            pos(0, 0),
            &[pos(1, 1), pos(1, 3), pos(3, 1), pos(2, 2)],
            &[pos(0, 4), pos(4, 0), pos(3, 4), pos(4, 3)],
        );
        let rep = rigged.safe_teleport().unwrap();
        assert_eq!(rep.state, RunState::Playing);
        assert_eq!(rigged.player, pos(4, 4));

        // 3. Impossible 3x3 board where a robot at (1, 1) can reach every tile in 1 step:
        //    falls back to random and flags `unsafe_teleport = true`.
        let mut impossible = Run::custom(9, 3, 3, pos(0, 0), &[pos(1, 1)], &[]);
        let rep_imp = impossible.safe_teleport().unwrap();
        assert!(rep_imp.unsafe_teleport);
        assert_eq!(rep_imp.state, RunState::Caught);
    }

    #[test]
    fn safe_teleport_refills_every_third_cleared_board_up_to_five() {
        let mut run = Run::custom(1, 9, 9, pos(4, 4), &[pos(1, 3), pos(1, 5)], &[]);
        run.safe_teleports = 4;
        for expected_tp in [4, 4, 5, 5, 5, 5] {
            run.robots = vec![
                Robot { id: 1, pos: pos(1, 3), prev: pos(1, 3) },
                Robot { id: 2, pos: pos(1, 5), prev: pos(1, 5) },
            ];
            run.scraps.clear();
            run.player = pos(4, 4);
            run.state = RunState::Playing;
            let rep = run.step_wait(false).unwrap();
            assert_eq!(rep.state, RunState::BoardCleared);
            assert_eq!(run.safe_teleports, expected_tp);
        }
    }

    #[test]
    fn daily_seed_determinism_same_board_and_sequence() {
        let seed = date_seed("2026-12-12");
        let mut a = Run::new(seed);
        let mut b = Run::new(seed);
        assert_eq!(a.board_hash(), b.board_hash());

        // Identical sequence of moves & safe teleports yields identical states.
        a.safe_teleport().unwrap();
        b.safe_teleport().unwrap();
        assert_eq!(a.player, b.player);
        assert_eq!(a.board_hash(), b.board_hash());

        a.step_wait(false).unwrap();
        b.step_wait(false).unwrap();
        assert_eq!(a.board_hash(), b.board_hash());

        let other = Run::new(date_seed("2026-12-13"));
        assert_ne!(Run::new(seed).board_hash(), other.board_hash());
    }

    #[test]
    fn last_stand_ends_correctly_on_clear_and_catch_with_double_kill_points() {
        // Scrap wall shields player at (5, 5) from robots at (1, 5) and (9, 5).
        let mut win_run = Run::custom(
            1,
            11,
            11,
            pos(5, 5),
            &[pos(1, 5), pos(9, 5)],
            &[pos(4, 5), pos(6, 5)],
        );
        let end = win_run.run_last_stand().unwrap();
        assert_eq!(end, RunState::BoardCleared);
        assert_eq!(win_run.kills, 2);
        assert_eq!(win_run.last_stand_kills, 2);
        // 2 kills * 20 (x2 last stand) + 50 board clear = 90 pts.
        assert_eq!(win_run.score, 90);

        // Unobstructed robot catches player during last stand.
        let mut lose_run = Run::custom(1, 11, 11, pos(5, 5), &[pos(1, 5)], &[]);
        let end_lose = lose_run.run_last_stand().unwrap();
        assert_eq!(end_lose, RunState::Caught);
        assert_eq!(lose_run.turns, 4);
    }
}

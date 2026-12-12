//! Robots Rush — modern phone-first tactical take on BSD Unix `robots`.

mod audio;
mod daily;
mod platform;
mod render;
mod sim;
mod ui;

use macroquad::miniquad;
use macroquad::prelude::*;

use audio::{Audio, Sfx};
use daily::ScoreRecord;
use render::{draw_board, BoardFx, BoardLayout};
use sim::{
    pos, MoveReject, Pos, Run, RunState, TurnReport, BOARD_CLEAR_PTS, BOARD_H, BOARD_W,
    DIRECTIONS, KILL_PTS, LAST_STAND_BONUS_PTS,
};
use ui::{draw_rounded_box, Align, Pointer, Theme, Ui};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const GIT_SHA: &str = env!("ROBOTS_GIT_SHA");

const MUTE_KEY: &str = "robots-rush-muted";
const GHOSTS_KEY: &str = "robots-rush-ghosts";
const TUTORIAL_KEY: &str = "robots-rush-tutorial-seen";

// Accessibility action codes shared with JS via `robots_sync` / `robots_action`.
const ACT_PLAY: i32 = 1;
const ACT_DAILY: i32 = 2;
const ACT_MOVE: i32 = 3; // arg = 0..8 matching DIRECTIONS
const ACT_WAIT: i32 = 4;
const ACT_SAFE_TP: i32 = 5;
const ACT_RAND_TP: i32 = 6;
const ACT_STAND: i32 = 7;
const ACT_GHOSTS: i32 = 8;
const ACT_PAUSE: i32 = 9;
const ACT_RESUME: i32 = 10;
const ACT_NEW_RUN: i32 = 11;
const ACT_SHARE: i32 = 12;
const ACT_MUTE: i32 = 13;
const ACT_TITLE: i32 = 14;

const LAST_STAND_INTERVAL: f32 = 1.0 / 6.0;

fn window_conf() -> Conf {
    Conf {
        window_title: "Robots Rush".to_string(),
        window_width: 1280,
        window_height: 800,
        high_dpi: true,
        sample_count: 1,
        ..Default::default()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Screen {
    Title,
    Game,
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum GameMode {
    Play,
    Daily { date: String },
}

struct Session {
    run: Run,
    mode: GameMode,
    fx: BoardFx,
    paused: bool,
    last_stand: bool,
    stand_timer: f32,
    clear_timer: f32,
    caught_timer: f32,
    result_saved: bool,
    new_best: bool,
    last_layout: Option<BoardLayout>,
}

impl Session {
    fn new(seed: u32, mode: GameMode) -> Self {
        Session {
            run: Run::new(seed),
            mode,
            fx: BoardFx::new(),
            paused: false,
            last_stand: false,
            stand_timer: 0.0,
            clear_timer: 0.0,
            caught_timer: 0.0,
            result_saved: false,
            new_best: false,
            last_layout: None,
        }
    }

    fn show_result(&self, reduced_motion: bool) -> bool {
        let wait = if reduced_motion { 0.12 } else { 0.38 };
        self.run.state == RunState::Caught && self.caught_timer >= wait
    }
}

#[derive(Default, Clone, Copy)]
struct KeyFrame {
    shift_l: bool,
    plain_l: bool,
    shift_n: bool,
    plain_n: bool,
}

#[derive(Default)]
struct InputCollector {
    touches: Vec<(miniquad::TouchPhase, u64, f32, f32)>,
    mouse: bool,
    keys: KeyFrame,
}

impl miniquad::EventHandler for InputCollector {
    fn update(&mut self) {}
    fn draw(&mut self) {}
    fn touch_event(&mut self, phase: miniquad::TouchPhase, id: u64, x: f32, y: f32) {
        self.touches.push((phase, id, x, y));
    }
    fn mouse_motion_event(&mut self, _x: f32, _y: f32) {
        self.mouse = true;
    }
    fn mouse_button_down_event(&mut self, _b: miniquad::MouseButton, _x: f32, _y: f32) {
        self.mouse = true;
    }
    fn key_down_event(&mut self, keycode: miniquad::KeyCode, keymods: miniquad::KeyMods, repeat: bool) {
        if repeat {
            return;
        }
        match keycode {
            miniquad::KeyCode::L => {
                if keymods.shift {
                    self.keys.shift_l = true;
                } else {
                    self.keys.plain_l = true;
                }
            }
            miniquad::KeyCode::N => {
                if keymods.shift {
                    self.keys.shift_n = true;
                } else {
                    self.keys.plain_n = true;
                }
            }
            _ => {}
        }
    }
}

fn dlog(debug: bool, json: &str) {
    if debug {
        platform::log(&format!("ROBOTS {json}"));
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

struct App {
    screen: Screen,
    session: Option<Session>,
    demo_run: Run,
    daily_date: String,
    seed_override: Option<u32>,
    best: ScoreRecord,
    daily_best: Option<ScoreRecord>,
    ghosts_on: bool,
    tutorial_seen: bool,
    reduced_motion: bool,
    audio: Audio,
    debug: bool,
    time: f32,
    ready_sent: bool,
    ui: Ui,
    press_at: Option<Vec2>,
    touch_mode: bool,
    input_sub: usize,
    ui_touch: Option<u64>,
    touch_pos: Vec2,
    key_frame: KeyFrame,
    state_dirty: bool,
    state_reason: &'static str,
    ui_sig: String,
    a11y_sig: String,
    a11y_announce: Option<String>,
    a11y_ids: Vec<(i32, i32, String)>,
    focus_sig: String,
}

impl App {
    fn new() -> Self {
        let debug = platform::query_int("debug").unwrap_or(0) > 0;
        let seed_override = platform::query_int("seed").map(|v| (v as u32).max(1));
        let daily_param = platform::query_str("daily");
        let daily_date = daily_param
            .as_deref()
            .and_then(daily::parse_date_override)
            .unwrap_or_else(daily::today_utc_string);

        let best = daily::load_all_time_best();
        let daily_best = daily::load_daily_best(&daily_date);
        // Sound is ON by default (`M` toggles).
        let muted = platform::store_get(MUTE_KEY).is_some_and(|s| s.trim() == "1");
        // Ghost preview is ON by default (`G` toggles).
        let ghosts_on = !platform::store_get(GHOSTS_KEY).is_some_and(|s| s.trim() == "0");
        let tutorial_seen = platform::store_get(TUTORIAL_KEY).is_some_and(|s| s.trim() == "1");

        simulate_mouse_with_touch(false);
        let input_sub = macroquad::input::utils::register_input_subscriber();

        App {
            screen: Screen::Title,
            session: None,
            demo_run: Run::new(2026_1212),
            daily_date,
            seed_override,
            best,
            daily_best,
            ghosts_on,
            tutorial_seen,
            reduced_motion: platform::reduced_motion(),
            audio: Audio::new(muted),
            debug,
            time: 0.0,
            ready_sent: false,
            ui: Ui::new(Pointer {
                pos: Vec2::ZERO,
                down: false,
                pressed: false,
                released: false,
                press_at: None,
                consumed: false,
            }),
            press_at: None,
            touch_mode: platform::coarse_pointer(),
            input_sub,
            ui_touch: None,
            touch_pos: vec2(-1000.0, -1000.0),
            key_frame: KeyFrame::default(),
            state_dirty: true,
            state_reason: "init",
            ui_sig: String::new(),
            a11y_sig: String::new(),
            a11y_announce: None,
            a11y_ids: Vec::new(),
            focus_sig: String::new(),
        }
    }

    fn mark_state(&mut self, reason: &'static str) {
        self.state_dirty = true;
        self.state_reason = reason;
    }

    fn mark_tutorial_seen(&mut self) {
        if !self.tutorial_seen {
            self.tutorial_seen = true;
            platform::store_set(TUTORIAL_KEY, "1");
        }
    }

    fn start_play(&mut self) {
        self.audio.start();
        self.mark_tutorial_seen();
        let seed = self.seed_override.unwrap_or_else(daily::random_seed);
        self.session = Some(Session::new(seed, GameMode::Play));
        self.screen = Screen::Game;
        self.audio.play(Sfx::Click);
        self.a11y_announce = Some("New run started. Board 1, 8 robots.".to_string());
        self.mark_state("start_play");
    }

    fn start_daily(&mut self) {
        self.audio.start();
        self.mark_tutorial_seen();
        let date = self.daily_date.clone();
        let seed = daily::date_seed(&date);
        self.session = Some(Session::new(seed, GameMode::Daily { date: date.clone() }));
        self.screen = Screen::Game;
        self.audio.play(Sfx::Click);
        self.a11y_announce = Some(format!("Daily Board {date} started. Board 1, 8 robots."));
        self.mark_state("start_daily");
    }

    fn restart_current_mode(&mut self) {
        match self.session.as_ref().map(|s| s.mode.clone()) {
            Some(GameMode::Daily { .. }) => self.start_daily(),
            _ => self.start_play(),
        }
    }

    fn go_title(&mut self) {
        self.screen = Screen::Title;
        self.session = None;
        self.audio.play(Sfx::Click);
        self.a11y_announce = Some("Title screen.".to_string());
        self.mark_state("title");
    }

    fn toggle_mute(&mut self) {
        self.audio.start();
        let m = !self.audio.muted;
        self.audio.set_muted(m);
        platform::store_set(MUTE_KEY, if m { "1" } else { "0" });
        if !m {
            self.audio.play(Sfx::Click);
        }
        self.a11y_announce = Some(if m { "Sound off." } else { "Sound on." }.to_string());
        self.mark_state("mute");
    }

    fn toggle_ghosts(&mut self) {
        self.audio.start();
        self.ghosts_on = !self.ghosts_on;
        platform::store_set(GHOSTS_KEY, if self.ghosts_on { "1" } else { "0" });
        self.audio.play(Sfx::Click);
        self.a11y_announce = Some(
            if self.ghosts_on {
                "Ghost preview on."
            } else {
                "Ghost preview off."
            }
            .to_string(),
        );
        self.mark_state("ghosts");
    }

    fn trigger_share(&mut self) {
        let Some(sess) = self.session.as_ref() else { return };
        let txt = match &sess.mode {
            GameMode::Daily { date } => daily::share_text(date, sess.run.score, sess.run.board),
            GameMode::Play => format!(
                "Robots Rush: {} pts, board {} {}",
                sess.run.score,
                sess.run.board,
                daily::SHARE_URL
            ),
        };
        platform::share(&txt);
        self.audio.play(Sfx::Click);
        dlog(
            self.debug,
            &format!(r#"{{"ev":"share","text":"{}"}}"#, json_escape(&txt)),
        );
    }

    fn record_run_end(&mut self) {
        let Some(sess) = self.session.as_mut() else { return };
        if sess.result_saved {
            return;
        }
        sess.result_saved = true;
        let score = sess.run.score;
        let board = sess.run.board;
        let (best_all, nb_all) = daily::save_all_time_best(score, board);
        self.best = best_all;
        let nb = match &sess.mode {
            GameMode::Daily { date } => {
                let (db, nb_daily) = daily::save_daily_best(date, score, board);
                self.daily_best = Some(db);
                nb_daily
            }
            GameMode::Play => nb_all,
        };
        sess.new_best = nb;
    }

    fn handle_turn_report(&mut self, rep: TurnReport, kind: &'static str, teleported: bool) {
        let reduced = self.reduced_motion;
        let mut clear_msg = None;
        let mut caught_msg = None;

        if let Some(sess) = self.session.as_mut() {
            sess.fx.on_turn(&rep, teleported, reduced);
            match rep.state {
                RunState::Playing => {
                    if teleported {
                        self.audio.play(Sfx::Teleport);
                        let msg = if rep.unsafe_teleport {
                            format!(
                                "Emergency teleport! No completely safe tile; {} safe left.",
                                sess.run.safe_teleports
                            )
                        } else if kind == "safe_teleport" {
                            format!("Safe teleport, {} left.", sess.run.safe_teleports)
                        } else {
                            "Random teleport.".to_string()
                        };
                        self.a11y_announce = Some(msg);
                    } else if rep.kills > 0 {
                        self.audio.play(Sfx::Crash);
                    } else {
                        self.audio.play(Sfx::Step);
                    }
                }
                RunState::BoardCleared => {
                    sess.last_stand = false;
                    sess.clear_timer = 0.0;
                    self.audio.play(Sfx::Clear);
                    let bonus_txt = if rep.safe_bonus_awarded {
                        " +1 safe teleport!"
                    } else {
                        ""
                    };
                    clear_msg = Some((
                        sess.run.board,
                        sess.run.score,
                        sess.run.safe_teleports,
                        format!(
                            "Board {} cleared! Score {}.{}",
                            sess.run.board, sess.run.score, bonus_txt
                        ),
                    ));
                }
                RunState::Caught => {
                    sess.last_stand = false;
                    sess.caught_timer = 0.0;
                    self.audio.play(Sfx::Caught);
                    caught_msg = Some((
                        sess.run.board,
                        sess.run.score,
                        sess.run.turns,
                        format!(
                            "Caught on board {}! Final score {} points.",
                            sess.run.board, sess.run.score
                        ),
                    ));
                }
            }
        }

        if let Some((board, score, safe_tp, msg)) = clear_msg {
            self.a11y_announce = Some(msg);
            dlog(
                self.debug,
                &format!(
                    r#"{{"ev":"board_clear","board":{board},"score":{score},"safe_teleports":{safe_tp}}}"#
                ),
            );
        }
        if let Some((board, score, turns, msg)) = caught_msg {
            self.record_run_end();
            self.a11y_announce = Some(msg);
            dlog(
                self.debug,
                &format!(r#"{{"ev":"caught","board":{board},"score":{score},"turns":{turns}}}"#),
            );
        }
        self.mark_state(kind);
    }

    fn do_move_dir(&mut self, dx: i32, dy: i32) {
        let Some(sess) = self.session.as_mut() else { return };
        if sess.paused {
            return;
        }
        if sess.last_stand {
            sess.last_stand = false;
            self.mark_state("stand_cancel");
            return;
        }
        let target = pos(sess.run.player.x + dx, sess.run.player.y + dy);
        match sess.run.step_dir(dx, dy) {
            Ok(rep) => self.handle_turn_report(rep, "move", false),
            Err(rej) => self.handle_reject(rej, Some(target)),
        }
    }

    fn do_wait(&mut self) {
        let Some(sess) = self.session.as_mut() else { return };
        if sess.paused {
            return;
        }
        if sess.last_stand {
            sess.last_stand = false;
            self.mark_state("stand_cancel");
            return;
        }
        match sess.run.step_wait(false) {
            Ok(rep) => self.handle_turn_report(rep, "wait", false),
            Err(rej) => self.handle_reject(rej, None),
        }
    }

    fn do_safe_teleport(&mut self) {
        let Some(sess) = self.session.as_mut() else { return };
        if sess.paused {
            return;
        }
        sess.last_stand = false;
        match sess.run.safe_teleport() {
            Ok(rep) => self.handle_turn_report(rep, "safe_teleport", true),
            Err(rej) => self.handle_reject(rej, None),
        }
    }

    fn do_random_teleport(&mut self) {
        let Some(sess) = self.session.as_mut() else { return };
        if sess.paused {
            return;
        }
        sess.last_stand = false;
        match sess.run.random_teleport() {
            Ok(rep) => self.handle_turn_report(rep, "random_teleport", true),
            Err(rej) => self.handle_reject(rej, None),
        }
    }

    fn toggle_last_stand(&mut self) {
        let Some(sess) = self.session.as_mut() else { return };
        if sess.paused || sess.run.state != RunState::Playing || sess.run.robots.is_empty() {
            return;
        }
        sess.last_stand = !sess.last_stand;
        sess.stand_timer = 0.0;
        self.audio.play(Sfx::Click);
        if sess.last_stand {
            self.a11y_announce = Some("Last stand started. Tap anywhere to cancel.".to_string());
            // Take the first Last Stand step immediately so single-turn clears feel responsive.
            if let Ok(rep) = sess.run.step_wait(true) {
                self.handle_turn_report(rep, "last_stand", false);
                return;
            }
        } else {
            self.a11y_announce = Some("Last stand cancelled.".to_string());
        }
        self.mark_state("last_stand_toggle");
    }

    fn handle_reject(&mut self, rej: MoveReject, tile: Option<Pos>) {
        self.audio.play(Sfx::Reject);
        if let Some(sess) = self.session.as_mut() {
            let in_bounds_tile = tile.filter(|&p| sess.run.in_bounds(p));
            sess.fx.on_reject(in_bounds_tile, rej == MoveReject::NotAdjacent);
        }
        let msg = match rej {
            MoveReject::IntoScrap => Some("Blocked by scrap heap."),
            MoveReject::OntoRobot => Some("Cannot step onto a robot."),
            MoveReject::NoSafeTeleports => Some("No safe teleports left."),
            _ => None,
        };
        if let Some(m) = msg {
            self.a11y_announce = Some(m.to_string());
        }
    }

    fn set_paused(&mut self, p: bool) {
        let Some(sess) = self.session.as_mut() else { return };
        if sess.run.state != RunState::Playing || sess.paused == p {
            return;
        }
        sess.paused = p;
        sess.last_stand = false;
        self.audio.play(Sfx::Click);
        self.a11y_announce = Some(if p { "Game paused." } else { "Game resumed." }.to_string());
        dlog(self.debug, &format!(r#"{{"ev":"pause","paused":{p}}}"#));
        self.mark_state(if p { "pause" } else { "resume" });
    }

    fn active_screen_name(&self) -> &'static str {
        match self.screen {
            Screen::Title => "title",
            Screen::Game => match self.session.as_ref() {
                Some(s) if s.paused => "pause",
                Some(s) if s.show_result(self.reduced_motion) => "result",
                _ => "game",
            },
        }
    }

    fn apply_a11y_actions(&mut self) {
        for (code, arg) in platform::take_actions() {
            match code {
                ACT_PLAY => self.start_play(),
                ACT_DAILY => self.start_daily(),
                ACT_MOVE => {
                    if let Some(&(dx, dy, _)) = DIRECTIONS.get(arg.max(0) as usize) {
                        self.do_move_dir(dx, dy);
                    }
                }
                ACT_WAIT => self.do_wait(),
                ACT_SAFE_TP => self.do_safe_teleport(),
                ACT_RAND_TP => self.do_random_teleport(),
                ACT_STAND => self.toggle_last_stand(),
                ACT_GHOSTS => self.toggle_ghosts(),
                ACT_PAUSE => self.set_paused(true),
                ACT_RESUME => self.set_paused(false),
                ACT_NEW_RUN => self.restart_current_mode(),
                ACT_SHARE => self.trigger_share(),
                ACT_MUTE => self.toggle_mute(),
                ACT_TITLE => self.go_title(),
                _ => {}
            }
        }
    }

    fn daily_button_label(&self) -> String {
        if let Some(db) = self.daily_best.filter(|b| b.score > 0) {
            format!("Daily · {} · {} pts", self.daily_date, db.score)
        } else {
            format!("Daily Board · {}", self.daily_date)
        }
    }

    fn sync_a11y(&mut self) {
        let snd = if self.audio.muted { "Sound: off" } else { "Sound: on" };
        let gh = if self.ghosts_on { "Ghosts: on" } else { "Ghosts: off" };
        let b = |label: &str, code: i32, arg: i32, id: &str| {
            (label.to_string(), code, arg, id.to_string())
        };

        let screen_name = self.active_screen_name();
        let buttons: Vec<(String, i32, i32, String)> = match screen_name {
            "title" => vec![
                b("Play", ACT_PLAY, 0, "play"),
                b(&self.daily_button_label(), ACT_DAILY, 0, "daily"),
                b(gh, ACT_GHOSTS, 0, "ghosts"),
                b(snd, ACT_MUTE, 0, "mute"),
            ],
            "pause" => vec![
                b("Resume", ACT_RESUME, 0, "resume"),
                b("New run", ACT_NEW_RUN, 0, "new_run"),
                b("Daily", ACT_DAILY, 0, "daily"),
                b(gh, ACT_GHOSTS, 0, "ghosts"),
                b(snd, ACT_MUTE, 0, "mute"),
                b("Title", ACT_TITLE, 0, "title"),
            ],
            "result" => {
                let is_daily = self
                    .session
                    .as_ref()
                    .is_some_and(|s| matches!(s.mode, GameMode::Daily { .. }));
                let mut v = Vec::new();
                if is_daily {
                    v.push(b("Share", ACT_SHARE, 0, "share"));
                    v.push(b("New run", ACT_NEW_RUN, 0, "new_run"));
                    v.push(b("Title", ACT_TITLE, 0, "title"));
                } else {
                    v.push(b("New run", ACT_NEW_RUN, 0, "new_run"));
                    v.push(b("Daily", ACT_DAILY, 0, "daily"));
                    v.push(b("Share", ACT_SHARE, 0, "share"));
                    v.push(b("Title", ACT_TITLE, 0, "title"));
                }
                v.push(b(snd, ACT_MUTE, 0, "mute"));
                v
            }
            _ => {
                let mut v = Vec::new();
                if let Some(sess) = self.session.as_ref() {
                    if sess.run.state == RunState::Playing {
                        for (idx, &(dx, dy, dir_name)) in DIRECTIONS.iter().enumerate() {
                            let p = pos(sess.run.player.x + dx, sess.run.player.y + dy);
                            if sess.run.in_bounds(p) {
                                v.push(b(
                                    &format!("Move {dir_name}"),
                                    ACT_MOVE,
                                    idx as i32,
                                    &format!("move_{dir_name}"),
                                ));
                            }
                        }
                        v.push(b("Wait", ACT_WAIT, 0, "wait"));
                    }
                    v.push(b(
                        &format!("Safe teleport ({} left)", sess.run.safe_teleports),
                        ACT_SAFE_TP,
                        0,
                        "safe",
                    ));
                    v.push(b("Random teleport", ACT_RAND_TP, 0, "random"));
                    v.push(b(
                        if sess.last_stand { "Stop last stand" } else { "Last stand" },
                        ACT_STAND,
                        0,
                        "stand",
                    ));
                }
                v.push(b(gh, ACT_GHOSTS, 0, "ghosts"));
                v.push(b("Pause", ACT_PAUSE, 0, "pause"));
                v.push(b(snd, ACT_MUTE, 0, "mute"));
                v
            }
        };

        let btns_json: Vec<String> = buttons
            .iter()
            .map(|(label, code, arg, id)| {
                format!(
                    r#"{{"label":"{}","code":{code},"arg":{arg},"id":"{id}"}}"#,
                    json_escape(label)
                )
            })
            .collect();
        self.a11y_ids = buttons.into_iter().map(|(_, c, a, id)| (c, a, id)).collect();
        let sig = format!(r#""screen":"{screen_name}","buttons":[{}]"#, btns_json.join(","));
        let announce = self.a11y_announce.take();
        if sig != self.a11y_sig || announce.is_some() {
            self.a11y_sig = sig.clone();
            let extra = match announce {
                Some(msg) => format!(r#","announce":"{}""#, json_escape(&msg)),
                None => String::new(),
            };
            platform::sync(&format!("{{{sig}{extra}}}"));
        }
    }

    fn draw_focus(&mut self) {
        let focus = platform::focused().and_then(|(c, a)| {
            let id = self
                .a11y_ids
                .iter()
                .find(|(ic, ia, _)| *ic == c && *ia == a)
                .map(|(_, _, id)| id.clone())?;
            let r = self
                .ui
                .buttons
                .iter()
                .rev()
                .find(|(bid, _)| *bid == id)
                .map(|(_, r)| *r)?;
            Some((id, r, c, a))
        });
        if let Some((_, r, _, _)) = &focus {
            ui::focus_ring(*r, &self.ui.theme);
        }
        let sig = match &focus {
            Some((id, r, c, a)) => format!(
                r#"{{"ev":"focus","id":"{id}","code":{c},"arg":{a},"x":{:.0},"y":{:.0},"w":{:.0},"h":{:.0}}}"#,
                r.x, r.y, r.w, r.h
            ),
            None => r#"{"ev":"focus","id":null}"#.to_string(),
        };
        if sig != self.focus_sig {
            dlog(self.debug, &sig);
            self.focus_sig = sig;
        }
    }

    fn log_buttons(&mut self) {
        let list: Vec<String> = self
            .ui
            .buttons
            .iter()
            .map(|(id, r)| {
                format!(
                    r#"{{"id":"{id}","x":{:.0},"y":{:.0},"w":{:.0},"h":{:.0}}}"#,
                    r.x, r.y, r.w, r.h
                )
            })
            .collect();
        let sig = list.join(",");
        let scr = self.active_screen_name();
        let payload = format!(r#"{{"ev":"ui","screen":"{scr}","buttons":[{sig}]}}"#);
        if payload != self.ui_sig {
            dlog(self.debug, &payload);
            self.ui_sig = payload;
        }
    }

    fn log_state_if_needed(&mut self) {
        if !self.state_dirty {
            return;
        }
        self.state_dirty = false;
        if !self.debug {
            return;
        }
        let scr = self.active_screen_name();
        let reason = self.state_reason;
        let daily_best = self.daily_best.map(|b| b.score).unwrap_or(0);
        let best_score = self.best.score;
        let ghosts = self.ghosts_on;

        if let Some(sess) = self.session.as_ref() {
            let r = &sess.run;
            let (mode_str, date_str) = match &sess.mode {
                GameMode::Play => ("play", self.daily_date.as_str()),
                GameMode::Daily { date } => ("daily", date.as_str()),
            };
            let game_state = if sess.paused { "paused" } else { r.state.as_str() };
            let bots_json: Vec<String> = r
                .robots
                .iter()
                .map(|b| format!("[{},{}]", b.pos.x, b.pos.y))
                .collect();
            let scrap_json: Vec<String> = r
                .scraps
                .iter()
                .map(|s| format!("[{},{}]", s.x, s.y))
                .collect();
            let (bx, by, bw, bh, tpx) = sess
                .last_layout
                .map(|l| (l.grid.x, l.grid.y, l.grid.w, l.grid.h, l.tile))
                .unwrap_or((0.0, 0.0, 0.0, 0.0, 0.0));
            dlog(
                true,
                &format!(
                    r#"{{"ev":"state","reason":"{reason}","screen":"{scr}","mode":"{mode_str}","daily_date":"{date_str}","game_state":"{game_state}","paused":{},"last_stand":{},"ghosts":{ghosts},"board":{},"boards_cleared":{},"score":{},"kills":{},"last_stand_kills":{},"best_score":{best_score},"daily_best":{daily_best},"turns":{},"seed":{},"hash":"{:08x}","safe_teleports":{},"unsafe_teleport":{},"w":{},"h":{},"board_rect":[{bx:.1},{by:.1},{bw:.1},{bh:.1}],"tile_px":{tpx:.1},"player":[{},{}],"robots":[{}],"robots_count":{},"scrap":[{}],"scrap_count":{}}}"#,
                    sess.paused,
                    sess.last_stand,
                    r.board,
                    r.boards_cleared,
                    r.score,
                    r.kills,
                    r.last_stand_kills,
                    r.turns,
                    r.seed,
                    r.board_hash(),
                    r.safe_teleports,
                    r.unsafe_teleport_flag,
                    r.w,
                    r.h,
                    r.player.x,
                    r.player.y,
                    bots_json.join(","),
                    r.robots.len(),
                    scrap_json.join(","),
                    r.scraps.len()
                ),
            );
        } else {
            dlog(
                true,
                &format!(
                    r#"{{"ev":"state","reason":"{reason}","screen":"{scr}","mode":"none","daily_date":"{}","game_state":"title","ghosts":{ghosts},"board":0,"score":0,"best_score":{best_score},"daily_best":{daily_best},"robots_count":0,"scrap_count":0,"safe_teleports":3,"turns":0,"seed":0,"w":{BOARD_W},"h":{BOARD_H}}}"#,
                    self.daily_date
                ),
            );
        }
    }

    fn read_pointer(&mut self, dpi: f32) {
        let mut col = InputCollector::default();
        macroquad::input::utils::repeat_all_miniquad_input(&mut col, self.input_sub);
        self.key_frame = col.keys;
        if !col.touches.is_empty() {
            self.touch_mode = true;
        } else if col.mouse && self.ui_touch.is_none() {
            self.touch_mode = false;
        }

        if !self.touch_mode {
            self.ui_touch = None;
            let (mx, my) = mouse_position();
            let pressed = is_mouse_button_pressed(MouseButton::Left);
            let released = is_mouse_button_released(MouseButton::Left);
            if pressed {
                self.press_at = Some(vec2(mx, my));
            }
            self.ui.p = Pointer {
                pos: vec2(mx, my),
                down: is_mouse_button_down(MouseButton::Left),
                pressed,
                released,
                press_at: self.press_at,
                consumed: false,
            };
            return;
        }

        use miniquad::TouchPhase as Ph;
        let mut pressed = false;
        let mut released = false;
        let mut pos = if self.ui_touch.is_some() {
            self.touch_pos
        } else {
            vec2(-1000.0, -1000.0)
        };
        for (phase, id, x, y) in col.touches {
            let p = vec2(x, y) / dpi;
            match phase {
                Ph::Started => {
                    if self.ui_touch.is_none() {
                        self.ui_touch = Some(id);
                        self.press_at = Some(p);
                        pressed = true;
                        pos = p;
                    }
                }
                Ph::Moved => {
                    if self.ui_touch == Some(id) {
                        pos = p;
                    }
                }
                Ph::Ended | Ph::Cancelled => {
                    if self.ui_touch == Some(id) {
                        self.ui_touch = None;
                        released = true;
                        pos = p;
                        if phase == Ph::Cancelled {
                            self.press_at = None;
                        }
                    }
                }
            }
        }
        self.touch_pos = pos;
        self.ui.p = Pointer {
            pos,
            down: self.ui_touch.is_some(),
            pressed,
            released,
            press_at: self.press_at,
            consumed: false,
        };
    }

    fn frame(&mut self) {
        let dt = get_frame_time().min(0.05);
        self.time += dt;
        let sw = screen_width();
        let sh = screen_height();
        let dpi = screen_dpi_scale();
        self.ui.dpi = dpi;
        self.ui.k = (sw.min(sh) / 400.0).clamp(1.0, 1.32);
        self.ui.theme = if platform::light_theme() {
            Theme::light()
        } else {
            Theme::dark()
        };
        self.reduced_motion = platform::reduced_motion();
        self.ui.warm_fonts();

        self.read_pointer(dpi);
        self.ui.buttons.clear();
        self.apply_a11y_actions();

        clear_background(self.ui.theme.bg);

        if !self.ready_sent {
            self.ready_sent = true;
            platform::ready();
            self.mark_state("title");
        }

        match self.screen {
            Screen::Title => self.draw_title_screen(sw, sh),
            Screen::Game => self.update_and_draw_game(dt, sw, sh),
        }

        self.draw_focus();
        if self.ui.p.released {
            self.press_at = None;
        }
        if self.debug {
            self.log_buttons();
        }
        self.log_state_if_needed();
        self.sync_a11y();
    }

    // ------------------------------------------------------------------ Title

    fn draw_title_screen(&mut self, sw: f32, sh: f32) {
        let k = self.ui.k;
        let th = self.ui.theme;
        let short_land = sh < 460.0;

        // Subtle decorative background board behind the title card.
        let bg_avail = Rect::new(8.0, 8.0, sw - 16.0, sh - 16.0);
        let bg_layout = BoardLayout::fit(bg_avail, self.demo_run.w, self.demo_run.h);
        let demo_fx = BoardFx::new();
        draw_board(&self.demo_run, &bg_layout, &th, &demo_fx, None, None, self.time);
        let veil = if th.light {
            Color::new(0.94, 0.965, 1.0, 0.76)
        } else {
            Color::new(0.03, 0.055, 0.105, 0.74)
        };
        draw_rectangle(0.0, 0.0, sw, sh, veil);

        // Top-right corner toggles (Ghosts + Sound, >= 46 px).
        let btn_s = (46.0 * k).round().max(46.0);
        let mute_r = Rect::new(sw - btn_s - 8.0, 8.0, btn_s, btn_s);
        let ghost_r = Rect::new(mute_r.x - btn_s - 8.0, 8.0, btn_s, btn_s);

        let ghosts_on = self.ghosts_on;
        let muted = self.audio.muted;
        let daily_lbl = self.daily_button_label();
        let show_tut = !self.tutorial_seen;
        let best_score = self.best.score;
        let best_board = self.best.board;

        let ghost_clicked = self.ui.button_frame_ex("ghosts", ghost_r, true, false);
        ui::icon_ghost(ghost_r, th.ink, th.danger, ghosts_on);

        let mute_clicked = self.ui.button_frame_ex("mute", mute_r, true, false);
        ui::icon_speaker(mute_r, th.ink, th.danger, muted);

        // Centered Title Card.
        let card_w = if short_land {
            (sw - 32.0).min(520.0)
        } else {
            (sw - 24.0).min(420.0 * k)
        };
        let tut_h = if show_tut {
            if short_land { 66.0 } else { 78.0 * k }
        } else {
            0.0
        };
        let best_h = if best_score > 0 { 22.0 * k } else { 0.0 };
        let btns_h = if short_land { 50.0 } else { 112.0 * k };
        let header_h = if short_land { 92.0 } else { 114.0 * k };
        let card_h = (header_h + tut_h + btns_h + best_h + 26.0 * k).min(sh - 24.0);
        let card_x = ((sw - card_w) * 0.5).round();
        let card_y = ((sh - card_h) * 0.5).clamp(8.0, (sh - card_h - 8.0).max(8.0)).round();
        let card = Rect::new(card_x, card_y, card_w, card_h);
        self.ui.card(card, 20.0);

        let cx = card.x + card.w * 0.5;
        let mut cy = card.y + if short_land { 22.0 } else { 26.0 * k };
        self.ui.pill("PREVIEW", cx, cy, (11.0 * k).max(10.5), Align::Center);

        cy += if short_land { 29.0 } else { 36.0 * k };
        let title_sz = self
            .ui
            .fit_size("ROBOTS RUSH", if short_land { 30.0 } else { 36.0 * k }, card.w - 32.0);
        self.ui.text("ROBOTS RUSH", cx, cy, title_sz, th.ink, Align::Center);

        cy += if short_land { 24.0 } else { 28.0 * k };
        let sub = "Outsmart the swarm · lure bots into scrap";
        let sub_sz = self.ui.fit_size(sub, 14.5 * k, card.w - 28.0);
        self.ui.text(sub, cx, cy, sub_sz, th.ink_dim, Align::Center);

        if show_tut {
            let box_y = cy + if short_land { 16.0 } else { 20.0 * k };
            let box_h = if short_land { 56.0 } else { 66.0 * k };
            let tbox = Rect::new(card.x + 16.0, box_y, card.w - 32.0, box_h);
            draw_rounded_box(tbox, 12.0, 1.0, th.tile_a, th.surface_edge);
            let lines = [
                "Tap a tile next to you to move.",
                "Tap yourself to wait.",
                "Crash robots into each other.",
            ];
            let lsz = self.ui.fit_size(lines[0], if short_land { 12.5 } else { 13.5 * k }, tbox.w - 16.0);
            let step_y = box_h / 3.4;
            for (i, line) in lines.iter().enumerate() {
                let ly = tbox.y + box_h * 0.5 + (i as f32 - 1.0) * step_y;
                self.ui.text(line, cx, ly, lsz, th.ink, Align::Center);
            }
            cy = tbox.bottom();
        } else {
            cy += 8.0 * k;
        }

        let pad_x = 18.0;
        let btn_y = cy + if short_land { 12.0 } else { 16.0 * k };
        let (play_clicked, daily_clicked) = if short_land {
            let gap = 10.0;
            let bw = (card.w - pad_x * 2.0 - gap) * 0.5;
            let bh = 48.0;
            let p_r = Rect::new(card.x + pad_x, btn_y, bw, bh);
            let d_r = Rect::new(p_r.right() + gap, btn_y, bw, bh);
            let pc = self.ui.button_primary("play", p_r, "Play");
            let dc = self.ui.button("daily", d_r, &daily_lbl);
            cy = p_r.bottom();
            (pc, dc)
        } else {
            let bw = card.w - pad_x * 2.0;
            let bh = (50.0 * k).round().max(48.0);
            let p_r = Rect::new(card.x + pad_x, btn_y, bw, bh);
            let d_r = Rect::new(card.x + pad_x, p_r.bottom() + 10.0 * k, bw, bh);
            let pc = self.ui.button_primary("play", p_r, "Play");
            let dc = self.ui.button("daily", d_r, &daily_lbl);
            cy = d_r.bottom();
            (pc, dc)
        };

        if best_score > 0 {
            let best_txt = format!("All-time best: {best_score} pts (board {best_board})");
            let bsz = self.ui.fit_size(&best_txt, 13.0 * k, card.w - 28.0);
            self.ui.text(&best_txt, cx, cy + 15.0 * k, bsz, th.ink_dim, Align::Center);
        }

        // Bottom version badge.
        let badge = format!("v{VERSION} · {GIT_SHA}");
        self.ui.text(&badge, 12.0, sh - 14.0, 13.0, th.ink_dim, Align::Left);
        self.ui.text("© Kim Nyberg", sw - 12.0, sh - 14.0, 13.0, th.ink_dim, Align::Right);

        if ghost_clicked || is_key_pressed(KeyCode::G) {
            self.toggle_ghosts();
        } else if mute_clicked || is_key_pressed(KeyCode::M) {
            self.toggle_mute();
        } else if daily_clicked || is_key_pressed(KeyCode::D) {
            self.start_daily();
        } else if play_clicked
            || is_key_pressed(KeyCode::Enter)
            || is_key_pressed(KeyCode::Space)
            || is_key_pressed(KeyCode::KpEnter)
            || is_key_pressed(KeyCode::N)
        {
            self.start_play();
        }
    }

    // ------------------------------------------------------------------- Game

    fn update_and_draw_game(&mut self, dt: f32, sw: f32, sh: f32) {
        let reduced = self.reduced_motion;

        // 1. Timers: FX, Last Stand (~6 steps/s), BoardCleared transition, Caught delay.
        let mut do_stand_step = false;
        let mut advance_now = false;
        let mut result_just_opened = false;

        if let Some(sess) = self.session.as_mut() {
            sess.fx.update(dt);
            if !sess.paused {
                match sess.run.state {
                    RunState::Playing => {
                        if sess.last_stand {
                            sess.stand_timer += dt;
                            if sess.stand_timer >= LAST_STAND_INTERVAL {
                                sess.stand_timer -= LAST_STAND_INTERVAL;
                                do_stand_step = true;
                            }
                        }
                    }
                    RunState::BoardCleared => {
                        sess.clear_timer += dt;
                        let hold = if reduced { 0.35 } else { 0.75 };
                        if sess.clear_timer >= hold {
                            advance_now = true;
                        }
                    }
                    RunState::Caught => {
                        let before = sess.show_result(reduced);
                        sess.caught_timer += dt;
                        if !before && sess.show_result(reduced) {
                            result_just_opened = true;
                        }
                    }
                }
            }
        }

        if do_stand_step {
            let rep = self
                .session
                .as_mut()
                .and_then(|s| s.run.step_wait(true).ok());
            if let Some(r) = rep {
                self.handle_turn_report(r, "last_stand", false);
            }
        }
        if advance_now {
            if let Some(sess) = self.session.as_mut() {
                if sess.run.advance_board() {
                    self.a11y_announce = Some(format!(
                        "Board {}, {} robots.",
                        sess.run.board,
                        sess.run.robots.len()
                    ));
                    self.mark_state("next_board");
                }
            }
        }
        if result_just_opened {
            self.mark_state("result");
        }

        // 2. Compute responsive layout (side-column in short landscape 844x390,
        //    top HUD + bottom bar in portrait & desktop).
        let k = self.ui.k;
        let th = self.ui.theme;
        let side_mode = sw > sh * 1.15 && sh < 540.0;

        let (board_avail, hud_rects, bar_rects) = Self::compute_chrome_layout(sw, sh, k, side_mode);
        let (cols, rows) = self
            .session
            .as_ref()
            .map(|s| (s.run.w, s.run.h))
            .unwrap_or((BOARD_W, BOARD_H));
        let layout = BoardLayout::fit(board_avail, cols, rows);

        if let Some(sess) = self.session.as_mut() {
            let prev_tile = sess.last_layout.map(|l| l.tile as i32).unwrap_or(-1);
            sess.last_layout = Some(layout);
            if prev_tile != layout.tile as i32 {
                self.state_dirty = true;
                self.state_reason = "layout";
            }
        }

        // 3. Draw HUD & action bar buttons first so UI buttons consume taps cleanly.
        let (pause_r, ghost_r, mute_r, stats_r) = hud_rects;
        let [safe_r, rand_r, stand_r] = bar_rects;

        let (
            paused,
            show_res,
            board_no,
            score,
            bots_left,
            safe_left,
            last_stand,
            is_daily,
            playing_now,
        ) = {
            let s = self.session.as_ref().unwrap();
            (
                s.paused,
                s.show_result(reduced),
                s.run.board,
                s.run.score,
                s.run.robots.len(),
                s.run.safe_teleports,
                s.last_stand,
                matches!(s.mode, GameMode::Daily { .. }),
                s.run.state == RunState::Playing && !s.paused,
            )
        };
        let modal_open = paused || show_res;
        let ghosts_on = self.ghosts_on;
        let muted = self.audio.muted;

        // Top / Side HUD controls
        let pause_clicked = self.ui.button_frame_ex("pause", pause_r, !show_res, false);
        ui::icon_pause(pause_r, th.ink);

        let ghost_clicked = self.ui.button_frame_ex("ghosts", ghost_r, !modal_open, false);
        if ghost_r.w >= 86.0 {
            let lbl = if ghosts_on { "Ghosts: ON" } else { "Ghosts: OFF" };
            let sz = self.ui.fit_size(lbl, 13.5 * k, ghost_r.w - 12.0);
            self.ui
                .text(lbl, ghost_r.x + ghost_r.w * 0.5, ghost_r.y + ghost_r.h * 0.5, sz, th.ink, Align::Center);
        } else {
            ui::icon_ghost(ghost_r, th.ink, th.danger, ghosts_on);
        }

        let mute_clicked = self.ui.button_frame_ex("mute", mute_r, true, false);
        ui::icon_speaker(mute_r, th.ink, th.danger, muted);

        // HUD stats readout
        self.draw_hud_stats(stats_r, side_mode, is_daily, board_no, score, bots_left);

        // Action Bar (Safe teleport, Random teleport, Last stand)
        let safe_title = format!("Safe ({safe_left})");
        let safe_clicked = self.ui.action_button(
            "safe",
            safe_r,
            &safe_title,
            "teleport",
            playing_now && safe_left > 0,
            true,
        );
        let rand_clicked = self.ui.action_button(
            "random",
            rand_r,
            "Random",
            "teleport",
            playing_now,
            false,
        );
        let stand_title = if last_stand { "Stop!" } else { "Last Stand" };
        let stand_sub = if last_stand { "tap to stop" } else { "wait x2" };
        let stand_clicked = self.ui.action_button(
            "stand",
            stand_r,
            stand_title,
            stand_sub,
            playing_now && bots_left > 0,
            last_stand,
        );

        // 4. Register reachable board tiles in `ui.buttons` for keyboard focus rings,
        //    and draw the board + ghosts + animations.
        let hover_tile = if !self.touch_mode && !modal_open {
            layout.screen_to_tile(self.ui.p.pos)
        } else {
            None
        };

        if let Some(sess) = self.session.as_ref() {
            if sess.run.state == RunState::Playing && !modal_open {
                for &(_, _, dir_name) in &DIRECTIONS {
                    let (dx, dy, _) = DIRECTIONS.iter().find(|d| d.2 == dir_name).copied().unwrap();
                    let p = pos(sess.run.player.x + dx, sess.run.player.y + dy);
                    if sess.run.in_bounds(p) {
                        self.ui
                            .buttons
                            .push((format!("move_{dir_name}"), layout.tile_rect(p)));
                    }
                }
                self.ui
                    .buttons
                    .push(("wait".to_string(), layout.tile_rect(sess.run.player)));
            }

            let gp = if ghosts_on && sess.run.state == RunState::Playing {
                Some(sess.run.ghost_preview())
            } else {
                None
            };
            draw_board(
                &sess.run,
                &layout,
                &th,
                &sess.fx,
                gp.as_ref(),
                hover_tile,
                self.time,
            );

            // Board-cleared celebratory banner.
            if sess.run.state == RunState::BoardCleared {
                let bw = (layout.outer.w - 20.0).min(300.0 * k);
                let bh = 56.0 * k;
                let br = Rect::new(
                    layout.outer.x + (layout.outer.w - bw) * 0.5,
                    layout.outer.y + (layout.outer.h - bh) * 0.5,
                    bw,
                    bh,
                );
                self.ui.card(br, 14.0);
                let msg = format!("BOARD {} CLEARED! +{BOARD_CLEAR_PTS}", sess.run.board);
                let sz = self.ui.fit_size(&msg, 18.0 * k, bw - 20.0);
                self.ui
                    .text(&msg, br.x + bw * 0.5, br.y + bh * 0.5, sz, th.hero, Align::Center);
            }
        }

        // 5. Overlays (Pause / Result) OR active play input (touch/mouse/keyboard).
        if paused {
            self.draw_pause_overlay(sw, sh);
            return;
        }
        if show_res {
            self.draw_result_overlay(sw, sh);
            if mute_clicked || is_key_pressed(KeyCode::M) {
                self.toggle_mute();
            }
            return;
        }

        // Active play button clicks
        if pause_clicked {
            self.set_paused(true);
            return;
        }
        if ghost_clicked {
            self.toggle_ghosts();
            return;
        }
        if mute_clicked {
            self.toggle_mute();
            return;
        }
        if safe_clicked {
            self.do_safe_teleport();
            return;
        }
        if rand_clicked {
            self.do_random_teleport();
            return;
        }
        if stand_clicked {
            self.toggle_last_stand();
            return;
        }

        // Tap anywhere cancels active Last Stand, or advances BoardCleared early,
        // or taps an adjacent tile / self on the board.
        if self.ui.p.released && !self.ui.p.consumed {
            if last_stand {
                if let Some(sess) = self.session.as_mut() {
                    sess.last_stand = false;
                }
                self.a11y_announce = Some("Last stand cancelled.".to_string());
                self.mark_state("stand_cancel");
                return;
            }
            if self
                .session
                .as_ref()
                .is_some_and(|s| s.run.state == RunState::BoardCleared)
            {
                if let Some(sess) = self.session.as_mut() {
                    if sess.run.advance_board() {
                        self.mark_state("next_board");
                    }
                }
                return;
            }
            let start_tile = self.ui.p.press_at.and_then(|p| layout.screen_to_tile(p));
            let end_tile = layout.screen_to_tile(self.ui.p.pos);
            if let (Some(st), Some(et)) = (start_tile, end_tile) {
                if st == et {
                    let player = self.session.as_ref().unwrap().run.player;
                    if et == player {
                        self.do_wait();
                    } else if et.chebyshev(player) == 1 {
                        self.do_move_dir(et.x - player.x, et.y - player.y);
                    } else {
                        self.handle_reject(MoveReject::NotAdjacent, Some(et));
                    }
                    return;
                }
            }
        }

        // Keyboard input during active play.
        self.handle_game_keys();
    }

    fn compute_chrome_layout(
        sw: f32,
        sh: f32,
        k: f32,
        side_mode: bool,
    ) -> (Rect, (Rect, Rect, Rect, Rect), [Rect; 3]) {
        if side_mode {
            // Short landscape (e.g. 844x390): left HUD column, center board, right action column.
            let left_w = 164.0;
            let right_w = 174.0;
            let b = 48.0;
            let gap = 10.0;
            let pause_r = Rect::new(8.0, 8.0, b, b);
            let ghost_r = Rect::new(8.0 + b + gap, 8.0, b, b);
            let mute_r = Rect::new(8.0 + (b + gap) * 2.0, 8.0, b, b);
            let stats_r = Rect::new(8.0, 64.0, left_w, (sh - 72.0).max(80.0));

            let btn_h = ((sh - 40.0) / 3.0).clamp(48.0, 60.0).round();
            let col_gap = 10.0;
            let total_h = btn_h * 3.0 + col_gap * 2.0;
            let y0 = ((sh - total_h) * 0.5).round();
            let rx = sw - right_w - 8.0;
            let bar = [
                Rect::new(rx, y0, right_w, btn_h),
                Rect::new(rx, y0 + btn_h + col_gap, right_w, btn_h),
                Rect::new(rx, y0 + (btn_h + col_gap) * 2.0, right_w, btn_h),
            ];

            let bx = left_w + 16.0;
            let bw = (rx - 8.0 - bx).max(200.0);
            let board_avail = Rect::new(bx, 4.0, bw, sh - 8.0);
            (board_avail, (pause_r, ghost_r, mute_r, stats_r), bar)
        } else {
            // Portrait & tall tablet/desktop: top HUD strip, center board, bottom full-width row.
            let max_w = (sw - 16.0).min(740.0);
            let x0 = ((sw - max_w) * 0.5).round();
            let top_h = (46.0 * k).round().max(46.0);
            let top_y = 6.0;

            let pause_r = Rect::new(x0, top_y, top_h, top_h);
            let mute_r = Rect::new(x0 + max_w - top_h, top_y, top_h, top_h);
            let ghost_w = if max_w >= 460.0 { 104.0 * k } else { top_h };
            let ghost_r = Rect::new(mute_r.x - ghost_w - 6.0, top_y, ghost_w, top_h);
            let stats_r = Rect::new(
                pause_r.right() + 6.0,
                top_y,
                (ghost_r.x - pause_r.right() - 12.0).max(80.0),
                top_h,
            );

            let bot_h = (54.0 * k).round().max(52.0);
            let bot_y = sh - bot_h - 8.0;
            let gap = 8.0;
            let bw = ((max_w - gap * 2.0) / 3.0).floor();
            let bar = [
                Rect::new(x0, bot_y, bw, bot_h),
                Rect::new(x0 + bw + gap, bot_y, bw, bot_h),
                Rect::new(x0 + (bw + gap) * 2.0, bot_y, max_w - (bw + gap) * 2.0, bot_h),
            ];

            let avail_y = top_y + top_h + 6.0;
            let avail_h = (bot_y - 6.0 - avail_y).max(200.0);
            let board_avail = Rect::new(4.0, avail_y, sw - 8.0, avail_h);
            (board_avail, (pause_r, ghost_r, mute_r, stats_r), bar)
        }
    }

    fn draw_hud_stats(
        &self,
        r: Rect,
        side_mode: bool,
        is_daily: bool,
        board: u32,
        score: u32,
        bots: usize,
    ) {
        let th = self.ui.theme;
        let k = self.ui.k;
        draw_rounded_box(r, 12.0, 1.0, th.surface, th.surface_edge);
        if side_mode {
            let cx = r.x + r.w * 0.5;
            let mode_lbl = if is_daily { "DAILY" } else { "RUN" };
            self.ui.pill(mode_lbl, cx, r.y + 20.0, 10.5, Align::Center);
            let rows = [
                ("BOARD", format!("{board}")),
                ("SCORE", format!("{score}")),
                ("ROBOTS", format!("{bots}")),
            ];
            let step = ((r.h - 42.0) / 3.0).clamp(46.0, 74.0);
            for (i, (lbl, val)) in rows.iter().enumerate() {
                let y = r.y + 52.0 + i as f32 * step;
                self.ui.text(lbl, cx, y, 13.0, th.ink_dim, Align::Center);
                self.ui.text(val, cx, y + 21.0, 21.0, th.ink, Align::Center);
            }
        } else {
            let slots = 3.0;
            let sw = r.w / slots;
            let items = [
                (if is_daily { "DAILY BRD" } else { "BOARD" }, format!("{board}")),
                ("SCORE", format!("{score}")),
                ("ROBOTS", format!("{bots}")),
            ];
            for (i, (lbl, val)) in items.iter().enumerate() {
                let cx = r.x + sw * (i as f32 + 0.5);
                let lsz = self.ui.fit_size(lbl, (12.5 * k).max(12.5), sw - 6.0);
                let vsz = self.ui.fit_size(val, 18.0 * k, sw - 6.0);
                self.ui.text(lbl, cx, r.y + r.h * 0.29, lsz, th.ink_dim, Align::Center);
                self.ui.text(val, cx, r.y + r.h * 0.70, vsz, th.ink, Align::Center);
            }
        }
    }

    fn handle_game_keys(&mut self) {
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        let kf = self.key_frame;

        if is_key_pressed(KeyCode::P) || is_key_pressed(KeyCode::Escape) {
            if self.session.as_ref().is_some_and(|s| s.last_stand) && is_key_pressed(KeyCode::Escape)
            {
                if let Some(s) = self.session.as_mut() {
                    s.last_stand = false;
                }
                self.mark_state("stand_cancel");
                return;
            }
            self.set_paused(true);
            return;
        }
        if is_key_pressed(KeyCode::M) {
            self.toggle_mute();
            return;
        }
        if is_key_pressed(KeyCode::G) {
            self.toggle_ghosts();
            return;
        }
        // Shift+L = Last Stand (lowercase `l` is vi East!).
        if kf.shift_l || (shift && is_key_pressed(KeyCode::L)) {
            self.toggle_last_stand();
            return;
        }
        // Shift+N = New run (lowercase `n` is vi South-East!).
        if kf.shift_n || (shift && is_key_pressed(KeyCode::N)) {
            self.restart_current_mode();
            return;
        }
        if is_key_pressed(KeyCode::T) {
            self.do_safe_teleport();
            return;
        }
        if is_key_pressed(KeyCode::R) {
            self.do_random_teleport();
            return;
        }

        // Wait keys: `.`, `5` (numpad or top row), `Space`.
        if is_key_pressed(KeyCode::Period)
            || is_key_pressed(KeyCode::Kp5)
            || is_key_pressed(KeyCode::Key5)
            || is_key_pressed(KeyCode::Space)
        {
            self.do_wait();
            return;
        }

        // 8-direction movement: numpad 1-9, vi keys (hjklyubn), arrows + Home/End/PgUp/PgDn, WASD + QEZC.
        let dir = if is_key_pressed(KeyCode::Kp8)
            || is_key_pressed(KeyCode::Key8)
            || is_key_pressed(KeyCode::K)
            || is_key_pressed(KeyCode::Up)
            || is_key_pressed(KeyCode::W)
        {
            Some((0, -1))
        } else if is_key_pressed(KeyCode::Kp2)
            || is_key_pressed(KeyCode::Key2)
            || is_key_pressed(KeyCode::J)
            || is_key_pressed(KeyCode::Down)
            || is_key_pressed(KeyCode::S)
        {
            Some((0, 1))
        } else if is_key_pressed(KeyCode::Kp4)
            || is_key_pressed(KeyCode::Key4)
            || is_key_pressed(KeyCode::H)
            || is_key_pressed(KeyCode::Left)
            || is_key_pressed(KeyCode::A)
        {
            Some((-1, 0))
        } else if is_key_pressed(KeyCode::Kp6)
            || is_key_pressed(KeyCode::Key6)
            || (kf.plain_l && !kf.shift_l)
            || is_key_pressed(KeyCode::Right)
            || is_key_pressed(KeyCode::D)
        {
            Some((1, 0))
        } else if is_key_pressed(KeyCode::Kp7)
            || is_key_pressed(KeyCode::Key7)
            || is_key_pressed(KeyCode::Y)
            || is_key_pressed(KeyCode::Home)
            || is_key_pressed(KeyCode::Q)
        {
            Some((-1, -1))
        } else if is_key_pressed(KeyCode::Kp9)
            || is_key_pressed(KeyCode::Key9)
            || is_key_pressed(KeyCode::U)
            || is_key_pressed(KeyCode::PageUp)
            || is_key_pressed(KeyCode::E)
        {
            Some((1, -1))
        } else if is_key_pressed(KeyCode::Kp1)
            || is_key_pressed(KeyCode::Key1)
            || is_key_pressed(KeyCode::B)
            || is_key_pressed(KeyCode::End)
            || is_key_pressed(KeyCode::Z)
        {
            Some((-1, 1))
        } else if is_key_pressed(KeyCode::Kp3)
            || is_key_pressed(KeyCode::Key3)
            || (kf.plain_n && !kf.shift_n)
            || is_key_pressed(KeyCode::PageDown)
            || is_key_pressed(KeyCode::C)
        {
            Some((1, 1))
        } else {
            None
        };

        if let Some((dx, dy)) = dir {
            self.do_move_dir(dx, dy);
        }
    }

    // --------------------------------------------------------- Pause & Result

    fn draw_pause_overlay(&mut self, sw: f32, sh: f32) {
        let k = self.ui.k;
        let th = self.ui.theme;
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.02, 0.06, 0.52));

        let two_col = sh < 480.0;
        let pw = if two_col {
            (sw - 32.0).min(460.0)
        } else {
            (sw - 28.0).min(320.0 * k)
        };
        let bh = (48.0 * k).round().max(46.0);
        let gap = 10.0;
        let rows = if two_col { 3.0 } else { 6.0 };
        let ph = 62.0 * k + rows * bh + (rows - 1.0) * gap + 18.0;
        let card = Rect::new((sw - pw) * 0.5, ((sh - ph) * 0.5).max(8.0), pw, ph);
        self.ui.card(card, 18.0);
        self.ui
            .text("PAUSED", card.x + pw * 0.5, card.y + 30.0 * k, 23.0 * k, th.ink, Align::Center);

        let gh_lbl = if self.ghosts_on { "Ghosts: on" } else { "Ghosts: off" };
        let snd_lbl = if self.audio.muted { "Sound: off" } else { "Sound: on" };
        let specs = [
            ("resume", "Resume", true),
            ("new_run", "New run", false),
            ("daily", "Daily Board", false),
            ("ghosts", gh_lbl, false),
            ("mute", snd_lbl, false),
            ("title", "Title", false),
        ];

        let mut picked: Option<&str> = None;
        let pad_x = 16.0;
        let y0 = card.y + 56.0 * k;
        if two_col {
            let bw = (pw - pad_x * 2.0 - gap) * 0.5;
            for (i, (id, lbl, prim)) in specs.iter().enumerate() {
                let col = (i % 2) as f32;
                let row = (i / 2) as f32;
                let r = Rect::new(card.x + pad_x + col * (bw + gap), y0 + row * (bh + gap), bw, bh);
                let hit = if *prim {
                    self.ui.button_primary(id, r, lbl)
                } else {
                    self.ui.button(id, r, lbl)
                };
                if hit {
                    picked = Some(id);
                }
            }
        } else {
            let bw = pw - pad_x * 2.0;
            for (i, (id, lbl, prim)) in specs.iter().enumerate() {
                let r = Rect::new(card.x + pad_x, y0 + i as f32 * (bh + gap), bw, bh);
                let hit = if *prim {
                    self.ui.button_primary(id, r, lbl)
                } else {
                    self.ui.button(id, r, lbl)
                };
                if hit {
                    picked = Some(id);
                }
            }
        }

        if is_key_pressed(KeyCode::P)
            || is_key_pressed(KeyCode::Escape)
            || is_key_pressed(KeyCode::Enter)
            || is_key_pressed(KeyCode::Space)
        {
            picked = Some("resume");
        } else if is_key_pressed(KeyCode::G) {
            picked = Some("ghosts");
        } else if is_key_pressed(KeyCode::M) {
            picked = Some("mute");
        } else if is_key_pressed(KeyCode::N) {
            picked = Some("new_run");
        }

        match picked {
            Some("resume") => self.set_paused(false),
            Some("new_run") => self.restart_current_mode(),
            Some("daily") => self.start_daily(),
            Some("ghosts") => self.toggle_ghosts(),
            Some("mute") => self.toggle_mute(),
            Some("title") => self.go_title(),
            _ => {}
        }
    }

    fn draw_result_overlay(&mut self, sw: f32, sh: f32) {
        let k = self.ui.k;
        let th = self.ui.theme;
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.02, 0.06, 0.56));

        let (mode, board, cleared, score, kills, ls_kills, new_best) = {
            let s = self.session.as_ref().unwrap();
            (
                s.mode.clone(),
                s.run.board,
                s.run.boards_cleared,
                s.run.score,
                s.run.kills,
                s.run.last_stand_kills,
                s.new_best,
            )
        };
        let is_daily = matches!(mode, GameMode::Daily { .. });

        let short = sh < 440.0;
        let pw = (sw - 24.0).min(if short { 460.0 } else { 390.0 * k });
        let bh = (48.0 * k).round().max(48.0);
        let ph = (if short { 268.0 } else { 306.0 * k }).min(sh - 16.0);
        let card = Rect::new((sw - pw) * 0.5, ((sh - ph) * 0.5).max(8.0), pw, ph);
        self.ui.card(card, 20.0);

        let cx = card.x + pw * 0.5;
        let head = match &mode {
            GameMode::Daily { date } => format!("DAILY {date} · CAUGHT"),
            GameMode::Play => format!("CAUGHT ON BOARD {board}"),
        };
        let hsz = self.ui.fit_size(&head, if short { 18.0 } else { 21.0 * k }, pw - 28.0);
        self.ui
            .text(&head, cx, card.y + if short { 26.0 } else { 32.0 * k }, hsz, th.danger, Align::Center);

        let score_str = format!("{score} PTS");
        let ssz = self
            .ui
            .fit_size(&score_str, if short { 30.0 } else { 36.0 * k }, pw - 110.0);
        let sy = card.y + if short { 60.0 } else { 72.0 * k };
        if new_best {
            self.ui.text(&score_str, cx - 36.0, sy, ssz, th.ink, Align::Center);
            self.ui.pill("NEW BEST", cx + ssz * 1.45, sy, 10.5, Align::Left);
        } else {
            self.ui.text(&score_str, cx, sy, ssz, th.ink, Align::Center);
        }

        // Simple transparent score breakdown box.
        let box_y = card.y + if short { 86.0 } else { 102.0 * k };
        let box_h = if short { 84.0 } else { 98.0 * k };
        let fbox = Rect::new(card.x + 16.0, box_y, pw - 32.0, box_h);
        draw_rounded_box(fbox, 12.0, 1.0, th.tile_a, th.surface_edge);

        let rows = [
            (
                format!("Robots scrapped ({kills} x {KILL_PTS})"),
                format!("{}", kills * KILL_PTS),
            ),
            (
                format!("Last stand x2 bonus ({ls_kills} x {LAST_STAND_BONUS_PTS})"),
                format!("{}", ls_kills * LAST_STAND_BONUS_PTS),
            ),
            (
                format!("Boards cleared ({cleared} x {BOARD_CLEAR_PTS})"),
                format!("{}", cleared * BOARD_CLEAR_PTS),
            ),
        ];
        let rsz = if short { 13.0 } else { 14.0 * k };
        for (i, (lhs, rhs)) in rows.iter().enumerate() {
            let ry = fbox.y + box_h * (0.22 + i as f32 * 0.28);
            let lfit = self.ui.fit_size(lhs, rsz, fbox.w - 64.0);
            self.ui.text(lhs, fbox.x + 12.0, ry, lfit, th.ink_dim, Align::Left);
            self.ui.text(rhs, fbox.right() - 12.0, ry, rsz, th.ink, Align::Right);
        }

        let best_line = match &mode {
            GameMode::Daily { date } => {
                let db = self.daily_best.map(|b| b.score).unwrap_or(score);
                format!("Daily {date} best: {db} pts · All-time: {} pts", self.best.score)
            }
            GameMode::Play => format!(
                "All-time best: {} pts (board {})",
                self.best.score, self.best.board
            ),
        };
        let bsz = self.ui.fit_size(&best_line, 13.0 * k, pw - 28.0);
        self.ui
            .text(&best_line, cx, fbox.bottom() + (card.bottom() - bh - 14.0 - fbox.bottom()) * 0.5, bsz, th.ink_dim, Align::Center);

        // Action row at bottom of Result card (>= 48 px tall).
        let by = card.bottom() - bh - 14.0;
        let gap = 8.0;
        let mut act: Option<&str> = None;

        if is_daily {
            let bw = (pw - 32.0 - gap * 2.0) / 3.0;
            let mut bx = card.x + 16.0;
            if self.ui.button_primary("share", Rect::new(bx, by, bw, bh), "Share") {
                act = Some("share");
            }
            bx += bw + gap;
            if self.ui.button("new_run", Rect::new(bx, by, bw, bh), "New run") {
                act = Some("new_run");
            }
            bx += bw + gap;
            if self.ui.button("title", Rect::new(bx, by, bw, bh), "Title") {
                act = Some("title");
            }
        } else {
            let bw = (pw - 32.0 - gap * 3.0) / 4.0;
            let mut bx = card.x + 16.0;
            if self.ui.button_primary("new_run", Rect::new(bx, by, bw, bh), "New run") {
                act = Some("new_run");
            }
            bx += bw + gap;
            if self.ui.button("daily", Rect::new(bx, by, bw, bh), "Daily") {
                act = Some("daily");
            }
            bx += bw + gap;
            if self.ui.button("share", Rect::new(bx, by, bw, bh), "Share") {
                act = Some("share");
            }
            bx += bw + gap;
            if self.ui.button("title", Rect::new(bx, by, bw, bh), "Title") {
                act = Some("title");
            }
        }

        if is_key_pressed(KeyCode::N)
            || is_key_pressed(KeyCode::Enter)
            || is_key_pressed(KeyCode::Space)
            || is_key_pressed(KeyCode::KpEnter)
        {
            act = Some("new_run");
        } else if is_key_pressed(KeyCode::D) {
            act = Some("daily");
        }

        match act {
            Some("share") => self.trigger_share(),
            Some("new_run") => self.restart_current_mode(),
            Some("daily") => self.start_daily(),
            Some("title") => self.go_title(),
            _ => {}
        }
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut app = App::new();
    loop {
        app.frame();
        next_frame().await;
    }
}

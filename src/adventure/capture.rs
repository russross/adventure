//! A successful game starts from an exact scheduler and display boundary.

use std::cell::RefCell;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use super::{Adventure, Game, PreparedDisplay, Scheduler, VICTORY_DURATION, World};
use crate::input::{Controls, Difficulty};
use crate::recording::{GameplayInputs, Recording};
use crate::sound::Sound;
use crate::video::{Appearance, Contacts, Object, Picture};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    Victory,
    Select,
    Reset,
    Quit,
}

pub struct CompletedGame {
    pub started_at: SystemTime,
    pub game: Game,
    pub left_difficulty: Difficulty,
    pub right_difficulty: Difficulty,
    pub snapshot: String,
    pub inputs: GameplayInputs,
    pub ending: Ending,
}

#[derive(Default)]
pub(super) struct Capture {
    enabled: bool,
    active: Option<Attempt>,
    completed: Option<CompletedGame>,
}

struct Attempt {
    started_at: SystemTime,
    snapshot: String,
    game: Game,
    left_difficulty: Difficulty,
    right_difficulty: Difficulty,
    victory_remaining: Option<u8>,
}

#[derive(Serialize, Deserialize)]
struct Start {
    world: World,
    display: PreparedDisplay,
    drawn: Option<(Picture, Contacts)>,
    drawn_palettes: [[u8; 4]; 2],
    contacts: Contacts,
    scheduler: Scheduler,
    sound: Sound,
}

impl Adventure {
    pub fn enable_autosave(&mut self) {
        self.capture.enabled = true;
    }

    // The reset that launches play is already consumed. Resuming skips this
    // console poll once, then follows the same sound, movement and draw path.
    pub(super) fn start_capture(&mut self) -> Result<(), String> {
        if !self.capture.enabled {
            return Ok(());
        }
        let mut start = Start {
            world: self.world,
            display: self.display,
            drawn: self.drawn,
            drawn_palettes: self.drawn_palettes,
            contacts: self.contacts,
            scheduler: self.scheduler,
            sound: self.sound,
        };
        start.select_palette(false);
        let snapshot = serde_json::to_string(&start)
            .map_err(|error| format!("cannot capture game start: {error}"))?;
        self.capture.active = Some(Attempt {
            started_at: {
                #[cfg(all(feature = "web", target_arch = "wasm32"))]
                {
                    std::time::UNIX_EPOCH
                        + std::time::Duration::from_millis(crate::web::now() as u64)
                }
                #[cfg(not(all(feature = "web", target_arch = "wasm32")))]
                {
                    SystemTime::now()
                }
            },
            snapshot,
            game: self.world.game,
            left_difficulty: self.controls.left_difficulty,
            right_difficulty: self.controls.right_difficulty,
            victory_remaining: None,
        });
        self.session.gameplay = Some(RefCell::new(Recording::capture_gameplay()));
        Ok(())
    }

    // Even when the final active turn replaces the effect, its original
    // countdown provides the same endpoint in units of victory pictures.
    pub(super) fn latch_victory(&mut self) {
        if let Some(attempt) = &mut self.capture.active {
            attempt.victory_remaining = Some(VICTORY_DURATION);
        }
    }

    pub(super) fn advance_victory_capture(&mut self) {
        if let Some(remaining) = self
            .capture
            .active
            .as_mut()
            .and_then(|attempt| attempt.victory_remaining.as_mut())
        {
            *remaining -= 1;
            if *remaining == 0 {
                self.end_capture(Ending::Victory);
            }
        }
    }

    pub fn end_capture(&mut self, ending: Ending) {
        let Some(attempt) = self.capture.active.take() else {
            return;
        };
        let recording = self
            .session
            .gameplay
            .take()
            .expect("active gameplay capture");
        if attempt.victory_remaining.is_some() {
            self.capture.completed = Some(CompletedGame {
                started_at: attempt.started_at,
                game: attempt.game,
                left_difficulty: attempt.left_difficulty,
                right_difficulty: attempt.right_difficulty,
                snapshot: attempt.snapshot,
                inputs: recording.into_inner().into_gameplay(),
                ending,
            });
        }
    }

    pub fn take_completed_game(&mut self) -> Option<CompletedGame> {
        self.capture.completed.take()
    }

    // Restore retained contacts and object identities independently of the
    // framebuffer. Geometry and its incremental paint cache can be rebuilt.
    pub fn from_recorded_start(
        snapshot: &str,
        inputs: GameplayInputs,
        color: bool,
    ) -> Result<Self, String> {
        let mut start: Start = serde_json::from_str(snapshot)
            .map_err(|error| format!("invalid game start: {error}"))?;
        start.select_palette(color);
        let mut game = Self {
            world: start.world,
            display: start.display,
            drawn: start.drawn,
            drawn_palettes: start.drawn_palettes,
            contacts: start.contacts,
            scheduler: start.scheduler,
            sound: start.sound,
            controls: Controls {
                reset: start.world.previous_reset,
                select: start.world.previous_select,
                color,
                ..Controls::default()
            },
            resume_after_console: true,
            ..Self::default()
        };
        if let Some((picture, _)) = &game.drawn {
            game.geometry.update(picture);
            game.video.compose(picture, &game.geometry);
        }
        game.session.gameplay = Some(RefCell::new(Recording::replay_gameplay(inputs)?));
        Ok(game)
    }
}

impl Start {
    fn select_palette(&mut self, color: bool) {
        let index = usize::from(color);
        apply_palette(
            self.display.palettes[index],
            &mut self.display.appearance,
            &mut self.display.objects,
        );
        if let Some((picture, _)) = &mut self.drawn {
            apply_palette(
                self.drawn_palettes[index],
                &mut picture.appearance,
                &mut picture.objects,
            );
        }
    }
}

fn apply_palette(
    [background, foreground, first, second]: [u8; 4],
    appearance: &mut Appearance,
    objects: &mut [Object; 2],
) {
    appearance.background = background;
    appearance.foreground = foreground;
    objects[0].line.color = first;
    objects[1].line.color = second;
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use adventure_trace::Control;

    use super::*;
    use crate::adventure::{Position, Room, SoundEffect};
    use crate::input::Direction;
    use crate::replay::ReplayHost;
    use crate::runtime::FrameHost;
    use crate::video::Frame;

    #[derive(Default)]
    struct Host(Controls);

    impl FrameHost for Host {
        fn sample_controls(&mut self) -> Result<Option<Controls>, String> {
            Ok(Some(self.0))
        }

        fn present(&mut self, _: &Frame, _: &Sound) -> Result<Option<Controls>, String> {
            self.sample_controls()
        }
    }

    #[test]
    fn winning_input_fixture_replays_from_its_start_with_live_palette() {
        let recording =
            Recording::replay(Cursor::new(include_str!("../../tests/easy.record"))).unwrap();
        let mut live = Adventure::default();
        live.enable_autosave();
        live.session.recording = Some(RefCell::new(recording));
        live.power_on(&mut Host::default()).unwrap();

        // Record the original pictures and contacts after the selection screen.
        let mut expected = Vec::new();
        let saved = (0..4_000)
            .find_map(|_| {
                live.advance_picture(&mut Host::default()).unwrap();
                if live.session.gameplay.is_some() || live.capture.completed.is_some() {
                    expected.push((
                        live.video.frame.pixels().to_vec(),
                        live.contacts,
                        live.sound.channels,
                    ));
                }
                live.take_completed_game()
            })
            .expect("fixture should finish and save a win");
        assert!(matches!(saved.ending, Ending::Victory));
        assert_eq!(expected.len() as u64, saved.inputs.frames);
        assert!(
            saved
                .inputs
                .changes
                .iter()
                .all(|change| change.control != Control::Color)
        );

        // Replay the same input stream twice. The palette may vary while the
        // collisions, endpoint, and sound stay identical on each picture.
        for change_palette in [false, true] {
            let inputs = GameplayInputs {
                frames: saved.inputs.frames,
                reads: saved.inputs.reads,
                changes: saved.inputs.changes.clone(),
            };
            let mut replay = Adventure::from_recorded_start(&saved.snapshot, inputs, true).unwrap();
            let mut different_picture = false;
            for (index, (pixels, contacts, sound)) in expected.iter().enumerate() {
                let mut host = Host(Controls {
                    color: !change_palette || index % 180 < 60,
                    left_difficulty: Difficulty::A,
                    right_difficulty: Difficulty::A,
                    ..Controls::default()
                });
                host.0.left.direction = Direction {
                    down: true,
                    ..Direction::default()
                };
                replay.advance_picture(&mut host).unwrap();
                assert_eq!(replay.contacts, *contacts, "picture {index}");
                assert_eq!(replay.sound.channels, *sound, "picture {index}");
                different_picture |= replay.video.frame.pixels() != pixels;
            }
            assert_eq!(different_picture, change_palette);
            assert!(replay.world.won);
            assert_eq!(replay.world.player, live.world.player);
        }
    }

    #[test]
    fn only_wins_are_kept_across_restarts_and_early_endings() {
        let mut live = Adventure::default();
        live.enable_autosave();
        let mut host = Host::default();
        live.power_on(&mut host).unwrap();

        // Select abandons the first attempt. The next Reset begins another
        // from the same SDL session and captures its then-current settings.
        live.controls.reset = true;
        live.advance_turn(&mut host).unwrap();
        live.controls.select = true;
        live.advance_turn(&mut host).unwrap();
        assert!(live.take_completed_game().is_none());

        for ending in [Ending::Select, Ending::Reset, Ending::Quit, Ending::Victory] {
            // Reset that opened the selection screen can still be in the
            // sampled history. A fresh press requires a sampled release.
            live.advance_turn(&mut host).unwrap();
            live.controls.reset = true;
            live.controls.left_difficulty = Difficulty::A;
            live.advance_turn(&mut host).unwrap();
            live.world.chalice = Position::new(Room::GoldTreasury, 32, 32);
            live.advance_turn(&mut host).unwrap();
            assert!(live.world.won);
            assert!(live.take_completed_game().is_none());

            match ending {
                Ending::Select => {
                    live.controls.select = true;
                    live.advance_turn(&mut host).unwrap();
                }
                Ending::Reset => {
                    live.controls.reset = true;
                    live.advance_turn(&mut host).unwrap();
                }
                Ending::Quit => {
                    assert!(!live.advance_picture(&mut ReplayHost::new(0)).unwrap());
                    live.end_capture(Ending::Quit);
                    live.initialize_world(&mut host).unwrap();
                }
                Ending::Victory => {
                    // An unrelated effect overwrites the victory registers.
                    // The original victory picture count still sets the end.
                    live.start_effect(SoundEffect::Drop, 4);
                    for _ in 1..VICTORY_DURATION {
                        live.advance_picture(&mut host).unwrap();
                        assert!(live.take_completed_game().is_none());
                    }
                    live.advance_picture(&mut host).unwrap();
                }
            }

            let saved = live.take_completed_game().unwrap();
            assert_eq!(saved.left_difficulty, Difficulty::A);
            assert_eq!(saved.ending, ending);
            assert!(live.take_completed_game().is_none());
        }
    }
}

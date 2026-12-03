//! Live and demo sessions share the active host and its presentation settings.

use crate::adventure::{Adventure, Ending};
use crate::replay::ReplayHost;
use crate::runtime::FrameHost;

use crate::player_store::PlayerStore;

pub trait PlayerHost: FrameHost {
    fn set_demo_active(&mut self, active: bool) -> Result<(), String>;
    fn take_demo_request(&mut self) -> bool;
    fn take_demo_exit(&mut self) -> bool;
    fn tv_color(&self) -> bool;
    fn no_saved_wins(&mut self);
    fn saved(&mut self, _store: &PlayerStore) -> Result<(), String> {
        Ok(())
    }
}

struct Demo {
    game: Adventure,
    frames: u64,
    id: i64,
}

impl Demo {
    fn choose(
        store: &PlayerStore,
        host: &impl PlayerHost,
        previous: Option<i64>,
    ) -> Result<Option<Self>, String> {
        store
            .random_demo(previous)?
            .map(|saved| {
                let frames = saved.inputs.frames;
                let game =
                    Adventure::from_recorded_start(&saved.snapshot, saved.inputs, host.tv_color())?;
                Ok(Self {
                    game,
                    frames,
                    id: saved.id,
                })
            })
            .transpose()
    }
}

pub fn run(
    live: &mut Adventure,
    host: &mut impl PlayerHost,
    mut store: PlayerStore,
) -> Result<(), String> {
    live.enable_autosave();
    if !live.power_on(host)? {
        return Ok(());
    }

    let mut demo: Option<Demo> = None;
    let mut previous_demo = None;
    let mut was_idle = false;
    loop {
        if let Some(current) = &mut demo {
            if current.frames > 0 {
                if !current.game.advance_picture(host)? {
                    break;
                }
                current.frames -= 1;
            }
            if host.take_demo_exit() {
                host.set_demo_active(false)?;
                demo = None;
                let Some(controls) = host.sample_controls()? else {
                    break;
                };
                live.controls = controls;
            } else if current.frames == 0 {
                // Quitting can reject the first picture after the game has
                // already latched victory. Reproduce that last update silently.
                if !current.game.world.won {
                    current.game.advance_picture(&mut ReplayHost::new(0))?;
                    if !current.game.world.won {
                        return Err("saved demo ended before victory".into());
                    }
                }
                demo = Demo::choose(&store, host, previous_demo)?;
                if demo.is_some() {
                    host.set_demo_active(true)?;
                } else {
                    host.set_demo_active(false)?;
                    let Some(controls) = host.sample_controls()? else {
                        break;
                    };
                    live.controls = controls;
                }
            }
            if let Some(current) = &demo {
                previous_demo = Some(current.id);
            }
            continue;
        }

        // The live instance, including a pending capture, stays intact while
        // a demo uses its own game state and logical-input clock.
        if !live.advance_picture(host)? {
            break;
        }
        if let Some(game) = live.take_completed_game() {
            store.save(game)?;
            host.saved(&store)?;
        }
        let idle = live.world.idle_periods & 0x80 != 0;
        let requested = host.take_demo_request();
        if requested || idle && !was_idle {
            demo = Demo::choose(&store, host, previous_demo)?;
            if let Some(current) = &demo {
                previous_demo = Some(current.id);
                host.set_demo_active(true)?;
            } else if requested {
                host.no_saved_wins();
            }
        }
        was_idle = idle;
    }

    live.end_capture(Ending::Quit);
    if let Some(game) = live.take_completed_game() {
        store.save(game)?;
        host.saved(&store)?;
    }
    Ok(())
}

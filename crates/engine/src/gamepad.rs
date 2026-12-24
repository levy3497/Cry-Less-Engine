//! Real controllers, in the window. What they do goes into `Input` under the
//! same names that a test or the tool use.

use crate::input::Input;
use gilrs::ff::{BaseEffect, BaseEffectType, Effect, EffectBuilder, Replay, Ticks};
use gilrs::{Axis, Button, EventType, Gilrs};

/// The name a game asks `pressed` for.
fn name(button: Button) -> Option<&'static str> {
    Some(match button {
        Button::South => "pad_south",
        Button::East => "pad_east",
        Button::West => "pad_west",
        Button::North => "pad_north",
        Button::DPadUp => "pad_up",
        Button::DPadDown => "pad_down",
        Button::DPadLeft => "pad_left",
        Button::DPadRight => "pad_right",
        Button::LeftTrigger => "pad_l1",
        Button::RightTrigger => "pad_r1",
        Button::LeftTrigger2 => "pad_l2",
        Button::RightTrigger2 => "pad_r2",
        Button::LeftThumb => "pad_l3",
        Button::RightThumb => "pad_r3",
        Button::Start => "pad_start",
        Button::Select => "pad_select",
        _ => return None,
    })
}

pub(crate) struct Pads {
    /// None when the system has no support for controllers.
    gilrs: Option<Gilrs>,
    /// The shake being played, and its strength.
    effect: Option<Effect>,
    strength: f32,
}

impl Pads {
    pub fn open() -> Self {
        let gilrs = Gilrs::new().map_err(|e| eprintln!("no controllers: {e}"));
        Self {
            gilrs: gilrs.ok(),
            effect: None,
            strength: 0.0,
        }
    }

    /// What happened since the last frame. Without focus it goes nowhere: the
    /// window already let go of everything.
    pub fn read(&mut self, input: &mut Input, focused: bool) {
        let Some(gilrs) = &mut self.gilrs else {
            return;
        };
        while let Some(event) = gilrs.next_event() {
            if let EventType::Disconnected = event.event {
                for held in input.held_names() {
                    if held.starts_with("pad_") {
                        input.release(&held);
                    }
                }
                input.sticks = Default::default();
            }
            if !focused {
                continue;
            }
            match event.event {
                EventType::ButtonPressed(button, _) => {
                    name(button).into_iter().for_each(|n| input.press(n.into()));
                }
                EventType::ButtonReleased(button, _) => {
                    name(button).into_iter().for_each(|n| input.release(n));
                }
                EventType::AxisChanged(axis, value, _) => {
                    let value = value.clamp(-1.0, 1.0);
                    match axis {
                        Axis::LeftStickX => input.sticks[0][0] = value,
                        Axis::LeftStickY => input.sticks[0][1] = value,
                        Axis::RightStickX => input.sticks[1][0] = value,
                        Axis::RightStickY => input.sticks[1][1] = value,
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    /// Makes every controller that can shake follow the strength asked for.
    pub fn shake(&mut self, strength: f32) {
        let Some(gilrs) = &mut self.gilrs else {
            return;
        };
        if strength == self.strength {
            return;
        }
        self.strength = strength;
        // Dropping the last one stops it.
        self.effect = None;
        let pads: Vec<_> = gilrs
            .gamepads()
            .filter(|(_, pad)| pad.is_ff_supported())
            .map(|(id, _)| id)
            .collect();
        if strength <= 0.0 || pads.is_empty() {
            return;
        }
        let magnitude = (strength * f32::from(u16::MAX)) as u16;
        let part = |kind| BaseEffect {
            kind,
            // Repeats until it is dropped.
            scheduling: Replay {
                play_for: Ticks::from_ms(1000),
                ..Default::default()
            },
            ..Default::default()
        };
        let effect = EffectBuilder::new()
            .add_effect(part(BaseEffectType::Strong { magnitude }))
            .add_effect(part(BaseEffectType::Weak { magnitude }))
            .gamepads(&pads)
            .finish(gilrs)
            .and_then(|effect| effect.play().map(|()| effect));
        self.effect = effect
            .map_err(|e| eprintln!("cannot shake the controller: {e}"))
            .ok();
    }
}

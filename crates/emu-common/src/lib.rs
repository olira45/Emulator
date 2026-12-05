#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemKind {
    Gb,
    Gbc,
    Gba,
    Nes,
    Snes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    X,
    Y,
    L,
    R,
    Start,
    Select,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct JoypadState(u16);

impl JoypadState {
    pub fn new() -> Self {
        Self(0)
    }

    pub fn set(&mut self, button: Button, pressed: bool) {
        let mask = 1u16 << (button as u8);
        if pressed {
            self.0 |= mask;
        } else {
            self.0 &= !mask;
        }
    }

    pub fn is_pressed(&self, button: Button) -> bool {
        (self.0 & (1u16 << (button as u8))) != 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RomError {
    TooSmall,
    InvalidHeader(&'static str),
    UnsupportedMapper(u16),
}

pub trait Console {
    fn system(&self) -> SystemKind;
    fn screen_width(&self) -> usize;
    fn screen_height(&self) -> usize;
    fn load_rom(&mut self, rom: &[u8]) -> Result<(), RomError>;
    fn reset(&mut self);
    fn step_frame(&mut self);
    fn frame_buffer(&self) -> &[u8];
    fn drain_audio_samples(&mut self, out: &mut Vec<f32>);
    fn set_input(&mut self, port: usize, state: JoypadState);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joypad_works() {
        let mut pad = JoypadState::new();
        pad.set(Button::A, true);
        pad.set(Button::Up, true);
        assert!(pad.is_pressed(Button::A));
        assert!(pad.is_pressed(Button::Up));
        assert!(!pad.is_pressed(Button::Start));

        pad.set(Button::A, false);
        assert!(!pad.is_pressed(Button::A));
        assert!(pad.is_pressed(Button::Up));
    }
}

use std::cell::RefCell;

use emu_common::{Button, Console, JoypadState};
use gb::GameBoy;

thread_local! {
    static GB: RefCell<GameBoy> = RefCell::new(GameBoy::new());
    static ROM_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn alloc_rom(len: usize) -> *mut u8 {
    ROM_BUF.with(|buf| {
        let mut b = buf.borrow_mut();
        b.resize(len, 0);
        b.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn load_rom() -> u32 {
    ROM_BUF.with(|buf| {
        let rom = buf.borrow();
        GB.with(|gb| u32::from(gb.borrow_mut().load_rom(&rom).is_ok()))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn step_frame() {
    GB.with(|gb| gb.borrow_mut().step_frame());
}

#[unsafe(no_mangle)]
pub extern "C" fn frame_ptr() -> *const u8 {
    GB.with(|gb| gb.borrow().frame_buffer().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn frame_len() -> usize {
    GB.with(|gb| gb.borrow().frame_buffer().len())
}

#[unsafe(no_mangle)]
pub extern "C" fn set_buttons(mask: u32) {
    let mut pad = JoypadState::new();
    pad.set(Button::Right, (mask & (1 << 0)) != 0);
    pad.set(Button::Left, (mask & (1 << 1)) != 0);
    pad.set(Button::Up, (mask & (1 << 2)) != 0);
    pad.set(Button::Down, (mask & (1 << 3)) != 0);
    pad.set(Button::A, (mask & (1 << 4)) != 0);
    pad.set(Button::B, (mask & (1 << 5)) != 0);
    pad.set(Button::Select, (mask & (1 << 6)) != 0);
    pad.set(Button::Start, (mask & (1 << 7)) != 0);
    GB.with(|gb| gb.borrow_mut().set_input(0, pad));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasm_bridge_steps_frame() {
        step_frame();
        assert_eq!(frame_len(), 160 * 144 * 4);
        assert!(!frame_ptr().is_null());
    }
}

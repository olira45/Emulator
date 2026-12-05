use std::cell::RefCell;

use emu_common::{Button, Console, JoypadState};
use gb::GameBoy;

thread_local! {
    static GB: RefCell<GameBoy> = RefCell::new(GameBoy::new());
    static ROM_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static AUDIO_BUF: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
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
    AUDIO_BUF.with(|audio| {
        let mut out = audio.borrow_mut();
        out.clear();
        GB.with(|gb| {
            let mut gb = gb.borrow_mut();
            gb.step_frame();
            gb.drain_audio_samples(&mut out);
        });
    });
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
pub extern "C" fn audio_ptr() -> *const f32 {
    AUDIO_BUF.with(|a| a.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn audio_len() -> usize {
    AUDIO_BUF.with(|a| a.borrow().len())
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

#[unsafe(no_mangle)]
pub extern "C" fn debug_pc() -> u32 {
    GB.with(|gb| gb.borrow().cpu.pc as u32)
}

#[unsafe(no_mangle)]
pub extern "C" fn debug_io() -> u32 {
    GB.with(|gb| {
        let g = gb.borrow();
        let ret = g.bus.read16(g.cpu.sp) as u32;
        let pal_set = g.bus.cgb.bg_pal.iter().any(|&b| b != 0xFF) as u32;
        let flags = pal_set
            | (u32::from(g.bus.cgb.double_speed) << 1)
            | ((g.bus.io[0x02] as u32 & 0x81) << 2);
        ret | (flags << 16) | ((g.bus.read(0xFF55) as u32) << 24)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn set_force_dmg(on: u32) {
    GB.with(|gb| gb.borrow_mut().bus.force_dmg = on != 0);
}

#[unsafe(no_mangle)]
pub extern "C" fn debug_more() -> u32 {
    GB.with(|gb| {
        let g = gb.borrow();
        (g.bus.cgb.pal_writes.min(0xFFFF))
            | ((u16::from_le_bytes([g.bus.cgb.bg_pal[0], g.bus.cgb.bg_pal[1]]) as u32) << 16)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn debug_bytes(addr: u32) -> u32 {
    GB.with(|gb| {
        let g = gb.borrow();
        let a = addr as u16;
        (g.bus.read(a) as u32)
            | ((g.bus.read(a.wrapping_add(1)) as u32) << 8)
            | ((g.bus.read(a.wrapping_add(2)) as u32) << 16)
            | ((g.bus.read(a.wrapping_add(3)) as u32) << 24)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasm_bridge_steps_frame_and_audio() {
        step_frame();
        assert_eq!(frame_len(), 160 * 144 * 4);
        assert!(!frame_ptr().is_null());
        assert!(audio_len() > 0);
        assert!(!audio_ptr().is_null());
    }
}

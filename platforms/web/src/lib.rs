use std::cell::{Cell, RefCell};
use emu_common::{Button, Console, JoypadState};
use gb::GameBoy;
use nes::Nes;
use snes::Snes;
use gba::Gba;

enum Active { Gb(GameBoy), Nes(Nes), Snes(Snes), Gba(Gba) }
impl Active {
    fn as_console(&self) -> &dyn Console { match self { Self::Gb(g) => g, Self::Nes(n) => n, Self::Snes(s) => s, Self::Gba(g) => g } }
    fn as_console_mut(&mut self) -> &mut dyn Console { match self { Self::Gb(g) => g, Self::Nes(n) => n, Self::Snes(s) => s, Self::Gba(g) => g } }
}

thread_local! {
    static EMU: RefCell<Active> = RefCell::new(Active::Gb(GameBoy::new()));
    static ROM_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static AUDIO_BUF: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
    static FORCE_DMG: Cell<bool> = const { Cell::new(false) };
}

#[unsafe(no_mangle)]
pub extern "C" fn alloc_rom(len: usize) -> *mut u8 {
    ROM_BUF.with(|b| { let mut v = b.borrow_mut(); v.resize(len, 0); v.as_mut_ptr() })
}

#[unsafe(no_mangle)]
pub extern "C" fn load_rom_kind(kind: u32) -> u32 {
    ROM_BUF.with(|buf| {
        let rom = buf.borrow();
        let mut next = match kind {
            2 => Active::Nes(Nes::new()),
            3 => Active::Snes(Snes::new()),
            4 => Active::Gba(Gba::new()),
            1 => { let mut g = GameBoy::new(); g.bus.force_dmg = FORCE_DMG.get(); Active::Gb(g) }
            _ if rom.starts_with(b"NES\x1a") => Active::Nes(Nes::new()),
            _ => { let mut g = GameBoy::new(); g.bus.force_dmg = FORCE_DMG.get(); Active::Gb(g) }
        };
        if next.as_console_mut().load_rom(&rom).is_ok() { EMU.with(|e| *e.borrow_mut() = next); 1 } else { 0 }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn load_rom() -> u32 {
    ROM_BUF.with(|buf| {
        let rom = buf.borrow();
        let mut next = if rom.starts_with(b"NES\x1a") { Active::Nes(Nes::new()) } else {
            let mut g = GameBoy::new(); g.bus.force_dmg = FORCE_DMG.get(); Active::Gb(g)
        };
        if next.as_console_mut().load_rom(&rom).is_ok() { EMU.with(|e| *e.borrow_mut() = next); 1 } else { 0 }
    })
}

#[unsafe(no_mangle)] pub extern "C" fn screen_width() -> usize { EMU.with(|e| e.borrow().as_console().screen_width()) }
#[unsafe(no_mangle)] pub extern "C" fn screen_height() -> usize { EMU.with(|e| e.borrow().as_console().screen_height()) }
#[unsafe(no_mangle)] pub extern "C" fn step_frame() {
    AUDIO_BUF.with(|a| { let mut out = a.borrow_mut(); out.clear(); EMU.with(|e| { let mut e = e.borrow_mut(); let c = e.as_console_mut(); c.step_frame(); c.drain_audio_samples(&mut out); }); });
}
#[unsafe(no_mangle)] pub extern "C" fn frame_ptr() -> *const u8 { EMU.with(|e| e.borrow().as_console().frame_buffer().as_ptr()) }
#[unsafe(no_mangle)] pub extern "C" fn frame_len() -> usize { EMU.with(|e| e.borrow().as_console().frame_buffer().len()) }
#[unsafe(no_mangle)] pub extern "C" fn audio_ptr() -> *const f32 { AUDIO_BUF.with(|a| a.borrow().as_ptr()) }
#[unsafe(no_mangle)] pub extern "C" fn audio_len() -> usize { AUDIO_BUF.with(|a| a.borrow().len()) }
#[unsafe(no_mangle)] pub extern "C" fn set_force_dmg(on: u32) {
    FORCE_DMG.set(on != 0);
    EMU.with(|e| if let Active::Gb(g) = &mut *e.borrow_mut() { g.bus.force_dmg = on != 0; });
}
#[unsafe(no_mangle)] pub extern "C" fn set_buttons(mask: u32) {
    let mut pad = JoypadState::new();
    pad.set(Button::Right, (mask & 1) != 0); pad.set(Button::Left, (mask & 2) != 0);
    pad.set(Button::Up, (mask & 4) != 0); pad.set(Button::Down, (mask & 8) != 0);
    pad.set(Button::A, (mask & 16) != 0); pad.set(Button::B, (mask & 32) != 0);
    pad.set(Button::Select, (mask & 64) != 0); pad.set(Button::Start, (mask & 128) != 0); pad.set(Button::X, (mask & 256) != 0); pad.set(Button::Y, (mask & 512) != 0); pad.set(Button::L, (mask & 1024) != 0); pad.set(Button::R, (mask & 2048) != 0);
    EMU.with(|e| e.borrow_mut().as_console_mut().set_input(0, pad));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn switches_between_gb_and_nes() {
        step_frame(); assert_eq!(screen_width(), 160);
        let mut rom = vec![0u8; 16 + 16384 + 8192];
        rom[0..4].copy_from_slice(b"NES\x1a"); rom[4] = 1; rom[5] = 1;
        let ptr = alloc_rom(rom.len());
        unsafe { std::ptr::copy_nonoverlapping(rom.as_ptr(), ptr, rom.len()); }
        assert_eq!(load_rom(), 1); assert_eq!(screen_width(), 256); assert_eq!(screen_height(), 240);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn switches_between_gb_and_nes() {
        step_frame(); assert_eq!(screen_width(), 160);
        let mut rom = vec![0u8; 16 + 16384 + 8192];
        rom[0..4].copy_from_slice(b"NES\x1a"); rom[4] = 1; rom[5] = 1;
        let ptr = alloc_rom(rom.len());
        unsafe { std::ptr::copy_nonoverlapping(rom.as_ptr(), ptr, rom.len()); }
        assert_eq!(load_rom(), 1); assert_eq!(screen_width(), 256); assert_eq!(screen_height(), 240);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn snes_debug() -> u32 {
    EMU.with(|e| {
        if let Active::Snes(s) = &mut *e.borrow_mut() {
            let pc = s.cpu.pc as u32;
            let op0 = s.bus.read(s.cpu.pbr, s.cpu.pc) as u32;
            let op1 = s.bus.read(s.cpu.pbr, s.cpu.pc.wrapping_add(1)) as u32;
            (pc & 0xFFFF) | (op0 << 16) | (op1 << 24)
        } else {
            0
        }
    })
}

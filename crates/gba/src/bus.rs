use crate::cartridge::Cartridge;
use crate::ppu::Ppu;
use emu_common::{Button, JoypadState};

pub struct Bus {
    pub cartridge: Option<Cartridge>,
    pub ppu: Ppu,
    pub ewram: Vec<u8>,
    pub iwram: Vec<u8>,
    pub io: Vec<u8>,
    pub joypad: JoypadState,
    pub interrupt_enable: u16,
    pub interrupt_flags: u16,
    pub timer_cnt: [u16; 4],
    pub timer_reload: [u16; 4],
    pub timer_val: [u16; 4],
}

impl Bus {
    pub fn new() -> Self {
        Self {
            cartridge: None,
            ppu: Ppu::new(),
            ewram: vec![0; 0x40000], // 256 KB
            iwram: vec![0; 0x8000],  // 32 KB
            io: vec![0; 0x400],
            joypad: JoypadState::new(),
            interrupt_enable: 0,
            interrupt_flags: 0,
            timer_cnt: [0; 4],
            timer_reload: [0; 4],
            timer_val: [0; 4],
        }
    }

    pub fn reset(&mut self) {
        self.ppu.reset();
        self.ewram.fill(0);
        self.iwram.fill(0);
        self.io.fill(0);
        self.interrupt_enable = 0;
        self.interrupt_flags = 0;
        self.timer_cnt = [0; 4];
        self.timer_reload = [0; 4];
        self.timer_val = [0; 4];
    }

    pub fn keyinput(&self) -> u16 {
        // GBA Key input: 0 = pressed, 1 = released
        let mut bits = 0x03FFu16;
        if self.joypad.is_pressed(Button::A) { bits &= !(1 << 0); }
        if self.joypad.is_pressed(Button::B) { bits &= !(1 << 1); }
        if self.joypad.is_pressed(Button::Select) { bits &= !(1 << 2); }
        if self.joypad.is_pressed(Button::Start) { bits &= !(1 << 3); }
        if self.joypad.is_pressed(Button::Right) { bits &= !(1 << 4); }
        if self.joypad.is_pressed(Button::Left) { bits &= !(1 << 5); }
        if self.joypad.is_pressed(Button::Up) { bits &= !(1 << 6); }
        if self.joypad.is_pressed(Button::Down) { bits &= !(1 << 7); }
        if self.joypad.is_pressed(Button::R) { bits &= !(1 << 8); }
        if self.joypad.is_pressed(Button::L) { bits &= !(1 << 9); }
        bits
    }

    pub fn read8(&self, addr: u32) -> u8 {
        match (addr >> 24) & 0xFF {
            0x02 => self.ewram[(addr as usize) & 0x3FFFF],
            0x03 => self.iwram[(addr as usize) & 0x7FFF],
            0x04 => self.read_io8(addr & 0x3FF),
            0x05 => self.ppu.palette[(addr as usize) & 0x3FF],
            0x06 => {
                let off = addr as usize & 0x1FFFF;
                let masked = if off >= 0x18000 { off - 0x8000 } else { off };
                self.ppu.vram[masked]
            }
            0x07 => self.ppu.oam[(addr as usize) & 0x3FF],
            0x08..=0x0D => self.cartridge.as_ref().map_or(0, |c| c.read8((addr as usize) & 0x1FFFFFF)),
            0x0E => self.cartridge.as_ref().map_or(0xFF, |c| c.sram.get((addr as usize) & 0xFFFF).copied().unwrap_or(0xFF)),
            _ => 0,
        }
    }

    pub fn read16(&self, addr: u32) -> u16 {
        let a = addr & !1;
        u16::from_le_bytes([self.read8(a), self.read8(a + 1)])
    }

    pub fn read32(&self, addr: u32) -> u32 {
        let a = addr & !3;
        u32::from_le_bytes([self.read8(a), self.read8(a + 1), self.read8(a + 2), self.read8(a + 3)])
    }

    pub fn write8(&mut self, addr: u32, val: u8) {
        match (addr >> 24) & 0xFF {
            0x02 => self.ewram[(addr as usize) & 0x3FFFF] = val,
            0x03 => self.iwram[(addr as usize) & 0x7FFF] = val,
            0x04 => self.write_io8(addr & 0x3FF, val),
            0x05 => self.ppu.palette[(addr as usize) & 0x3FF] = val,
            0x06 => {
                let off = addr as usize & 0x1FFFF;
                let masked = if off >= 0x18000 { off - 0x8000 } else { off };
                self.ppu.vram[masked] = val;
            }
            0x07 => self.ppu.oam[(addr as usize) & 0x3FF] = val,
            0x0E => if let Some(c) = &mut self.cartridge {
                let off = (addr as usize) & 0xFFFF;
                if off < c.sram.len() { c.sram[off] = val; }
            },
            _ => {}
        }
    }

    pub fn write16(&mut self, addr: u32, val: u16) {
        let a = addr & !1;
        let b = val.to_le_bytes();
        self.write8(a, b[0]);
        self.write8(a + 1, b[1]);
    }

    pub fn write32(&mut self, addr: u32, val: u32) {
        let a = addr & !3;
        let b = val.to_le_bytes();
        self.write8(a, b[0]);
        self.write8(a + 1, b[1]);
        self.write8(a + 2, b[2]);
        self.write8(a + 3, b[3]);
    }

    fn read_io8(&self, off: u32) -> u8 {
        match off {
            0x00 => self.ppu.dispcnt as u8,
            0x01 => (self.ppu.dispcnt >> 8) as u8,
            0x04 => self.ppu.dispstat as u8,
            0x05 => (self.ppu.dispstat >> 8) as u8,
            0x06 => self.ppu.vcount as u8,
            0x07 => (self.ppu.vcount >> 8) as u8,
            0x100..=0x10F => {
                let tmr = ((off - 0x100) / 4) as usize;
                let is_ctrl = (off & 2) != 0;
                let is_hi = (off & 1) != 0;
                if is_ctrl {
                    if is_hi { (self.timer_cnt[tmr] >> 8) as u8 } else { self.timer_cnt[tmr] as u8 }
                } else {
                    if is_hi { (self.timer_val[tmr] >> 8) as u8 } else { self.timer_val[tmr] as u8 }
                }
            }
            0x130 => self.keyinput() as u8,
            0x131 => (self.keyinput() >> 8) as u8,
            0x200 => self.interrupt_enable as u8,
            0x201 => (self.interrupt_enable >> 8) as u8,
            0x202 => self.interrupt_flags as u8,
            0x203 => (self.interrupt_flags >> 8) as u8,
            _ => self.io[off as usize],
        }
    }

    
    fn run_dma(&mut self, ch: usize) {
        let base = 0x0B0 + ch * 12;
        let cnt = self.read16(0x04000000 + base as u32 + 10);
        if (cnt & 0x8000) == 0 { return; } // Not enabled
        if ((cnt >> 12) & 3) != 0 { return; } // Immediate mode
        let mut src = self.read32(0x04000000 + base as u32);
        let mut dst = self.read32(0x04000000 + base as u32 + 4);
        let count = match self.read16(0x04000000 + base as u32 + 8) { 0 => if ch == 3 { 0x10000 } else { 0x4000 }, c => c as usize };
        let is_32 = (cnt & 0x0400) != 0;
        let src_step: i32 = match (cnt >> 7) & 3 { 0 => if is_32 { 4 } else { 2 }, 1 => if is_32 { -4 } else { -2 }, _ => 0 };
        let dst_step: i32 = match (cnt >> 5) & 3 { 0 | 3 => if is_32 { 4 } else { 2 }, 1 => if is_32 { -4 } else { -2 }, _ => 0 };
        for _ in 0..count {
            if is_32 {
                let v = self.read32(src); self.write32(dst, v);
                src = (src as i32 + src_step) as u32; dst = (dst as i32 + dst_step) as u32;
            } else {
                let v = self.read16(src); self.write16(dst, v);
                src = (src as i32 + src_step) as u32; dst = (dst as i32 + dst_step) as u32;
            }
        }
    }

    fn write_io8(&mut self, off: u32, val: u8) {
        self.io[off as usize] = val;
        match off {
            0x00 => self.ppu.dispcnt = (self.ppu.dispcnt & 0xFF00) | (val as u16),
            0x01 => self.ppu.dispcnt = (self.ppu.dispcnt & 0x00FF) | ((val as u16) << 8),
            0x04 => self.ppu.dispstat = (self.ppu.dispstat & 0xFFC7) | ((val as u16) & 0x0038),
            0x05 => self.ppu.dispstat = (self.ppu.dispstat & 0x00FF) | ((val as u16) << 8),
            0x08..=0x0F => {
                let bg = ((off - 0x08) / 2) as usize;
                if (off & 1) == 0 { self.ppu.bgcnt[bg] = (self.ppu.bgcnt[bg] & 0xFF00) | (val as u16); }
                else { self.ppu.bgcnt[bg] = (self.ppu.bgcnt[bg] & 0x00FF) | ((val as u16) << 8); }
            }
            0x10..=0x1F => {
                let bg = ((off - 0x10) / 4) as usize;
                let is_v = (off & 2) != 0;
                if is_v {
                    if (off & 1) == 0 { self.ppu.bgvofs[bg] = (self.ppu.bgvofs[bg] & 0xFF00) | (val as u16); }
                    else { self.ppu.bgvofs[bg] = (self.ppu.bgvofs[bg] & 0x00FF) | (((val as u16) & 1) << 8); }
                } else {
                    if (off & 1) == 0 { self.ppu.bghofs[bg] = (self.ppu.bghofs[bg] & 0xFF00) | (val as u16); }
                    else { self.ppu.bghofs[bg] = (self.ppu.bghofs[bg] & 0x00FF) | (((val as u16) & 1) << 8); }
                }
            }
            0x100..=0x10F => {
                let tmr = ((off - 0x100) / 4) as usize;
                let is_ctrl = (off & 2) != 0;
                let is_hi = (off & 1) != 0;
                if is_ctrl {
                    if is_hi { self.timer_cnt[tmr] = (self.timer_cnt[tmr] & 0x00FF) | ((val as u16) << 8); }
                    else {
                        let prev = self.timer_cnt[tmr];
                        self.timer_cnt[tmr] = (self.timer_cnt[tmr] & 0xFF00) | (val as u16);
                        if (prev & 0x80) == 0 && (val & 0x80) != 0 { self.timer_val[tmr] = self.timer_reload[tmr]; }
                    }
                } else {
                    if is_hi { self.timer_reload[tmr] = (self.timer_reload[tmr] & 0x00FF) | ((val as u16) << 8); }
                    else { self.timer_reload[tmr] = (self.timer_reload[tmr] & 0xFF00) | (val as u16); }
                }
            }
            0x0BA | 0x0C6 | 0x0D2 | 0x0DE => {
                let ch = match off { 0x0BA => 0, 0x0C6 => 1, 0x0D2 => 2, _ => 3 };
                self.run_dma(ch);
            }
            0x200 => self.interrupt_enable = (self.interrupt_enable & 0xFF00) | (val as u16),
            0x201 => self.interrupt_enable = (self.interrupt_enable & 0x00FF) | ((val as u16) << 8),
            0x202 => self.interrupt_flags &= !(val as u16),
            0x203 => self.interrupt_flags &= !((val as u16) << 8),
            _ => {}
        }
    }
}

impl Default for Bus { fn default() -> Self { Self::new() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gba_wram_and_keyinput_work() {
        let mut bus = Bus::new();
        bus.write32(0x02000040, 0x12345678);
        assert_eq!(bus.read32(0x02000040), 0x12345678);
        assert_eq!(bus.read16(0x02000040), 0x5678);
        assert_eq!(bus.read8(0x02000042), 0x34);

        assert_eq!(bus.keyinput(), 0x03FF); // all released
        bus.joypad.set(Button::A, true);
        assert_eq!(bus.keyinput() & 1, 0); // A pressed = 0
    }
}

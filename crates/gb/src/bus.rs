use crate::apu::Apu;
use crate::cartridge::Cartridge;
use crate::cgb::CgbState;
use emu_common::{Button, JoypadState};

pub struct Bus {
    pub cartridge: Option<Cartridge>,
    pub apu: Apu,
    pub cgb: CgbState,
    pub vram: [u8; 0x2000],
    pub wram: [u8; 0x1000],
    pub oam: [u8; 0x00A0],
    pub hram: [u8; 0x007F],
    pub io: [u8; 0x0080],
    pub ie: u8,
    pub force_dmg: bool,
    pub joypad: JoypadState,
    pub serial_out: Vec<u8>,
    div_cycles: u32,
    tima_cycles: u32,
    hdma_src: u16,
    hdma_dst: u16,
    hdma_len: u8,
    hdma_active: bool,
}

impl Bus {
    pub fn new() -> Self {
        let mut bus = Self {
            cartridge: None, apu: Apu::new(), cgb: CgbState::new(),
            vram: [0; 0x2000], wram: [0; 0x1000], oam: [0; 0x00A0],
            hram: [0; 0x007F], io: [0; 0x0080], ie: 0, force_dmg: false,
            joypad: JoypadState::new(), serial_out: Vec::new(),
            div_cycles: 0, tima_cycles: 0,
            hdma_src: 0, hdma_dst: 0x8000, hdma_len: 0xFF, hdma_active: false,
        };
        bus.io[0x40] = 0x91;
        bus
    }

    pub fn is_cgb(&self) -> bool {
        !self.force_dmg && self.cartridge.as_ref().is_some_and(|c| c.is_cgb)
    }

    pub fn reset(&mut self) {
        self.apu.reset();
        self.cgb = CgbState::new();
        self.vram.fill(0); self.wram.fill(0); self.oam.fill(0);
        self.hram.fill(0); self.io.fill(0); self.io[0x40] = 0x91;
        self.ie = 0; self.serial_out.clear();
        self.div_cycles = 0; self.tima_cycles = 0;
        self.hdma_src = 0; self.hdma_dst = 0x8000; self.hdma_len = 0xFF; self.hdma_active = false;
    }

    pub fn read(&self, addr: u16) -> u8 {
        match addr {
            0x0000..=0x7FFF => self.cartridge.as_ref().map_or(0xFF, |c| c.read_rom(addr)),
            0x8000..=0x9FFF => if self.is_cgb() && self.cgb.vram_bank == 1 { self.cgb.vram_bank1[(addr - 0x8000) as usize] } else { self.vram[(addr - 0x8000) as usize] },
            0xA000..=0xBFFF => self.cartridge.as_ref().map_or(0xFF, |c| c.read_ram(addr)),
            0xC000..=0xCFFF => self.wram[(addr - 0xC000) as usize],
            0xD000..=0xDFFF => self.cgb.wram_banks[self.cgb.wram_bank - 1][(addr - 0xD000) as usize],
            0xE000..=0xFDFF => self.read(addr - 0x2000),
            0xFE00..=0xFE9F => self.oam[(addr - 0xFE00) as usize],
            0xFEA0..=0xFEFF => 0xFF,
            0xFF00 => self.read_joypad(),
            0xFF10..=0xFF3F => self.apu.read_reg(addr),
            0xFF4D => if self.is_cgb() { (u8::from(self.cgb.double_speed) << 7) | 0x7E | u8::from(self.cgb.speed_armed) } else { 0xFF },
            0xFF4F => if self.is_cgb() { 0xFE | (self.cgb.vram_bank as u8) } else { 0xFF },
            0xFF55 => if self.is_cgb() { if self.hdma_active { self.hdma_len & 0x7F } else { 0xFF } } else { 0xFF },
            0xFF68 => self.cgb.bg_spec,
            0xFF69 => CgbState::read_pal(&self.cgb.bg_pal, self.cgb.bg_spec),
            0xFF6A => self.cgb.obj_spec,
            0xFF6B => CgbState::read_pal(&self.cgb.obj_pal, self.cgb.obj_spec),
            0xFF70 => if self.is_cgb() { 0xF8 | (self.cgb.wram_bank as u8) } else { 0xFF },
            0xFF01..=0xFF7F => self.io[(addr - 0xFF00) as usize],
            0xFF80..=0xFFFE => self.hram[(addr - 0xFF80) as usize],
            0xFFFF => self.ie,
        }
    }

    pub fn write(&mut self, addr: u16, val: u8) {
        match addr {
            0x0000..=0x7FFF => if let Some(c) = &mut self.cartridge { c.write_rom_control(addr, val); },
            0x8000..=0x9FFF => if self.is_cgb() && self.cgb.vram_bank == 1 { self.cgb.vram_bank1[(addr - 0x8000) as usize] = val; } else { self.vram[(addr - 0x8000) as usize] = val; },
            0xA000..=0xBFFF => if let Some(c) = &mut self.cartridge { c.write_ram(addr, val); },
            0xC000..=0xCFFF => self.wram[(addr - 0xC000) as usize] = val,
            0xD000..=0xDFFF => self.cgb.wram_banks[self.cgb.wram_bank - 1][(addr - 0xD000) as usize] = val,
            0xE000..=0xFDFF => self.write(addr - 0x2000, val),
            0xFE00..=0xFE9F => self.oam[(addr - 0xFE00) as usize] = val,
            0xFEA0..=0xFEFF => {}
            0xFF00 => self.io[0] = val & 0x30,
            0xFF02 => { self.io[2] = val; if val == 0x81 { self.serial_out.push(self.io[1]); } }
            0xFF04 => { self.io[0x04] = 0; self.div_cycles = 0; }
            0xFF10..=0xFF3F => self.apu.write_reg(addr, val),
            0xFF41 => self.io[0x41] = (self.io[0x41] & 0x07) | (val & 0x78) | 0x80,
            0xFF44 => {}
            0xFF46 => {
                self.io[0x46] = val;
                let base = (val as u16) << 8;
                for i in 0..0x00A0usize { self.oam[i] = self.read(base + i as u16); }
            }
            0xFF4D => if self.is_cgb() { self.cgb.speed_armed = (val & 1) != 0; },
            0xFF4F => if self.is_cgb() { self.cgb.vram_bank = (val & 1) as usize; },
            0xFF55 => self.start_hdma(val),
            0xFF68 => self.cgb.bg_spec = val,
            0xFF69 => { self.cgb.pal_writes += 1; CgbState::write_pal(&mut self.cgb.bg_pal, &mut self.cgb.bg_spec, val); }
            0xFF6A => self.cgb.obj_spec = val,
            0xFF6B => CgbState::write_pal(&mut self.cgb.obj_pal, &mut self.cgb.obj_spec, val),
            0xFF70 => if self.is_cgb() { self.cgb.wram_bank = ((val & 0x07) as usize).max(1); },
            0xFF01..=0xFF7F => self.io[(addr - 0xFF00) as usize] = val,
            0xFF80..=0xFFFE => self.hram[(addr - 0xFF80) as usize] = val,
            0xFFFF => self.ie = val,
        }
    }

    fn start_hdma(&mut self, val: u8) {
        if !self.is_cgb() { return; }
        if self.hdma_active && (val & 0x80) == 0 {
            self.hdma_active = false;
            return;
        }
        let src = ((self.io[0x51] as u16) << 8) | ((self.io[0x52] & 0xF0) as u16);
        let dst = 0x8000 | (((self.io[0x53] & 0x1F) as u16) << 8) | ((self.io[0x54] & 0xF0) as u16);
        let blocks = ((val & 0x7F) as usize) + 1;
        if (val & 0x80) == 0 {
            for i in 0..(blocks * 16) {
                let b = self.read(src.wrapping_add(i as u16));
                self.write(0x8000 | (dst.wrapping_add(i as u16) & 0x1FFF), b);
            }
            self.hdma_active = false;
            self.hdma_len = 0xFF;
        } else {
            self.hdma_src = src;
            self.hdma_dst = dst;
            self.hdma_len = val & 0x7F;
            self.hdma_active = true;
        }
    }

    pub fn step_hdma_hblank(&mut self) {
        if !self.hdma_active || !self.is_cgb() { return; }
        for i in 0..16u16 {
            let b = self.read(self.hdma_src.wrapping_add(i));
            self.write(0x8000 | (self.hdma_dst.wrapping_add(i) & 0x1FFF), b);
        }
        self.hdma_src = self.hdma_src.wrapping_add(16);
        self.hdma_dst = 0x8000 | (self.hdma_dst.wrapping_add(16) & 0x1FFF);
        if self.hdma_len == 0 {
            self.hdma_active = false;
            self.hdma_len = 0xFF;
        } else {
            self.hdma_len -= 1;
        }
    }

    pub fn step_timer(&mut self, cycles: u32) {
        self.div_cycles += cycles;
        while self.div_cycles >= 256 {
            self.div_cycles -= 256;
            self.io[0x04] = self.io[0x04].wrapping_add(1);
        }
        let tac = self.io[0x07];
        if (tac & 0x04) != 0 {
            let period = match tac & 0x03 { 0 => 1024, 1 => 16, 2 => 64, _ => 256 };
            self.tima_cycles += cycles;
            while self.tima_cycles >= period {
                self.tima_cycles -= period;
                let (next, overflow) = self.io[0x05].overflowing_add(1);
                if overflow {
                    self.io[0x05] = self.io[0x06];
                    self.io[0x0F] |= 0x04;
                } else {
                    self.io[0x05] = next;
                }
            }
        }
    }

    pub fn read16(&self, addr: u16) -> u16 {
        (self.read(addr.wrapping_add(1)) as u16) << 8 | (self.read(addr) as u16)
    }

    pub fn write16(&mut self, addr: u16, val: u16) {
        self.write(addr, (val & 0xFF) as u8);
        self.write(addr.wrapping_add(1), (val >> 8) as u8);
    }

    fn read_joypad(&self) -> u8 {
        let select = self.io[0] & 0x30;
        let mut low = 0x0F;
        if (select & 0x10) == 0 {
            if self.joypad.is_pressed(Button::Right) { low &= !0x01; }
            if self.joypad.is_pressed(Button::Left) { low &= !0x02; }
            if self.joypad.is_pressed(Button::Up) { low &= !0x04; }
            if self.joypad.is_pressed(Button::Down) { low &= !0x08; }
        }
        if (select & 0x20) == 0 {
            if self.joypad.is_pressed(Button::A) { low &= !0x01; }
            if self.joypad.is_pressed(Button::B) { low &= !0x02; }
            if self.joypad.is_pressed(Button::Select) { low &= !0x04; }
            if self.joypad.is_pressed(Button::Start) { low &= !0x08; }
        }
        0xC0 | select | low
    }
}

impl Default for Bus {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wram_and_echo_work() {
        let mut bus = Bus::new();
        bus.write(0xC123, 0x42);
        assert_eq!(bus.read(0xC123), 0x42);
        assert_eq!(bus.read(0xE123), 0x42);
    }

    #[test]
    fn cgb_vram_and_wram_banks_work() {
        let mut bus = Bus::new();
        let mut rom = vec![0u8; 0x8000];
        rom[0x0143] = 0x80; // GBC compatible
        bus.cartridge = Some(Cartridge::from_bytes(&rom).unwrap());

        bus.write(0x8000, 0xAA);
        bus.write(0xFF4F, 1);
        bus.write(0x8000, 0x55);
        assert_eq!(bus.read(0x8000), 0x55);
        bus.write(0xFF4F, 0);
        assert_eq!(bus.read(0x8000), 0xAA);

        bus.write(0xFF70, 3);
        bus.write(0xD000, 0x77);
        bus.write(0xFF70, 2);
        assert_eq!(bus.read(0xD000), 0x00);
        bus.write(0xFF70, 3);
        assert_eq!(bus.read(0xD000), 0x77);
    }
}

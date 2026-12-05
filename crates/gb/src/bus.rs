use crate::apu::Apu;
use crate::cartridge::Cartridge;
use emu_common::{Button, JoypadState};

pub struct Bus {
    pub cartridge: Option<Cartridge>,
    pub apu: Apu,
    pub vram: [u8; 0x2000],
    pub wram: [u8; 0x2000],
    pub oam: [u8; 0x00A0],
    pub hram: [u8; 0x007F],
    pub io: [u8; 0x0080],
    pub ie: u8,
    pub joypad: JoypadState,
    pub serial_out: Vec<u8>,
    div_cycles: u32,
    tima_cycles: u32,
}

impl Bus {
    pub fn new() -> Self {
        let mut bus = Self {
            cartridge: None,
            apu: Apu::new(),
            vram: [0; 0x2000],
            wram: [0; 0x2000],
            oam: [0; 0x00A0],
            hram: [0; 0x007F],
            io: [0; 0x0080],
            ie: 0,
            joypad: JoypadState::new(),
            serial_out: Vec::new(),
            div_cycles: 0,
            tima_cycles: 0,
        };
        bus.io[0x40] = 0x91;
        bus
    }

    pub fn reset(&mut self) {
        self.apu.reset();
        self.vram.fill(0);
        self.wram.fill(0);
        self.oam.fill(0);
        self.hram.fill(0);
        self.io.fill(0);
        self.io[0x40] = 0x91;
        self.ie = 0;
        self.serial_out.clear();
        self.div_cycles = 0;
        self.tima_cycles = 0;
    }

    pub fn read(&self, addr: u16) -> u8 {
        match addr {
            0x0000..=0x7FFF => self.cartridge.as_ref().map_or(0xFF, |c| c.read_rom(addr)),
            0x8000..=0x9FFF => self.vram[(addr - 0x8000) as usize],
            0xA000..=0xBFFF => self.cartridge.as_ref().map_or(0xFF, |c| c.read_ram(addr)),
            0xC000..=0xDFFF => self.wram[(addr - 0xC000) as usize],
            0xE000..=0xFDFF => self.wram[(addr - 0xE000) as usize],
            0xFE00..=0xFE9F => self.oam[(addr - 0xFE00) as usize],
            0xFEA0..=0xFEFF => 0xFF,
            0xFF00 => self.read_joypad(),
            0xFF10..=0xFF3F => self.apu.read_reg(addr),
            0xFF01..=0xFF7F => self.io[(addr - 0xFF00) as usize],
            0xFF80..=0xFFFE => self.hram[(addr - 0xFF80) as usize],
            0xFFFF => self.ie,
        }
    }

    pub fn write(&mut self, addr: u16, val: u8) {
        match addr {
            0x0000..=0x7FFF => {
                if let Some(c) = &mut self.cartridge {
                    c.write_rom_control(addr, val);
                }
            }
            0x8000..=0x9FFF => self.vram[(addr - 0x8000) as usize] = val,
            0xA000..=0xBFFF => {
                if let Some(c) = &mut self.cartridge {
                    c.write_ram(addr, val);
                }
            }
            0xC000..=0xDFFF => self.wram[(addr - 0xC000) as usize] = val,
            0xE000..=0xFDFF => self.wram[(addr - 0xE000) as usize] = val,
            0xFE00..=0xFE9F => self.oam[(addr - 0xFE00) as usize] = val,
            0xFEA0..=0xFEFF => {}
            0xFF00 => self.io[0] = val & 0x30,
            0xFF02 => {
                self.io[2] = val;
                if val == 0x81 {
                    self.serial_out.push(self.io[1]);
                }
            }
            0xFF04 => {
                self.io[0x04] = 0;
                self.div_cycles = 0;
            }
            0xFF10..=0xFF3F => self.apu.write_reg(addr, val),
            0xFF46 => {
                self.io[0x46] = val;
                let base = (val as u16) << 8;
                for i in 0..0x00A0usize {
                    self.oam[i] = self.read(base + i as u16);
                }
            }
            0xFF01..=0xFF7F => self.io[(addr - 0xFF00) as usize] = val,
            0xFF80..=0xFFFE => self.hram[(addr - 0xFF80) as usize] = val,
            0xFFFF => self.ie = val,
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
            let period = match tac & 0x03 {
                0 => 1024,
                1 => 16,
                2 => 64,
                _ => 256,
            };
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
        let lo = self.read(addr) as u16;
        let hi = self.read(addr.wrapping_add(1)) as u16;
        (hi << 8) | lo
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
    fn default() -> Self {
        Self::new()
    }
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
    fn joypad_register_reads_buttons() {
        let mut bus = Bus::new();
        bus.joypad.set(Button::A, true);
        bus.write(0xFF00, 0x10);
        assert_eq!(bus.read(0xFF00) & 0x01, 0);
    }

    #[test]
    fn oam_dma_copies_sprites() {
        let mut bus = Bus::new();
        bus.write(0xC200, 16);
        bus.write(0xC201, 8);
        bus.write(0xFF46, 0xC2);
        assert_eq!(bus.oam[0], 16);
        assert_eq!(bus.oam[1], 8);
    }

    #[test]
    fn timer_overflow_triggers_interrupt() {
        let mut bus = Bus::new();
        bus.write(0xFF06, 0x80);
        bus.write(0xFF05, 0xFF);
        bus.write(0xFF07, 0x05);
        bus.step_timer(16);
        assert_eq!(bus.io[0x05], 0x80);
        assert_eq!(bus.io[0x0F] & 0x04, 0x04);
    }

    #[test]
    fn apu_registers_route_through_bus() {
        let mut bus = Bus::new();
        bus.write(0xFF26, 0x80);
        bus.write(0xFF12, 0xF0);
        bus.write(0xFF14, 0x80);
        assert_eq!(bus.read(0xFF26) & 0x01, 0x01);
    }
}

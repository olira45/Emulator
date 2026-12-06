use crate::apu::Apu;
use crate::cartridge::Cartridge;
use crate::ppu::Ppu;
use emu_common::{Button, JoypadState};

pub struct Bus {
    pub cartridge: Option<Cartridge>,
    pub ppu: Ppu,
    pub apu: Apu,
    pub ram: [u8; 2048],
    pub controllers: [JoypadState; 2],
    ctrl_shift: [u8; 2],
    strobe: bool,
    pub dma_cycles: u32,
}

impl Bus {
    pub fn new() -> Self {
        Self {
            cartridge: None, ppu: Ppu::new(), apu: Apu::new(),
            ram: [0; 2048], controllers: [JoypadState::new(); 2],
            ctrl_shift: [0; 2], strobe: false, dma_cycles: 0,
        }
    }

    pub fn reset(&mut self) {
        self.ram.fill(0);
        self.ppu.reset();
        self.apu.reset();
        self.ctrl_shift = [0; 2];
        self.strobe = false;
        self.dma_cycles = 0;
    }

    fn controller_byte(pad: JoypadState) -> u8 {
        u8::from(pad.is_pressed(Button::A))
            | (u8::from(pad.is_pressed(Button::B)) << 1)
            | (u8::from(pad.is_pressed(Button::Select)) << 2)
            | (u8::from(pad.is_pressed(Button::Start)) << 3)
            | (u8::from(pad.is_pressed(Button::Up)) << 4)
            | (u8::from(pad.is_pressed(Button::Down)) << 5)
            | (u8::from(pad.is_pressed(Button::Left)) << 6)
            | (u8::from(pad.is_pressed(Button::Right)) << 7)
    }

    pub fn read(&mut self, addr: u16) -> u8 {
        match addr {
            0x0000..=0x1FFF => self.ram[(addr as usize) & 0x07FF],
            0x2000..=0x3FFF => self.ppu.cpu_read(self.cartridge.as_ref(), addr),
            0x4015 => self.apu.read_status(),
            0x4016 | 0x4017 => {
                let p = (addr - 0x4016) as usize;
                if self.strobe {
                    Self::controller_byte(self.controllers[p]) & 1
                } else {
                    let v = self.ctrl_shift[p] & 1;
                    self.ctrl_shift[p] = (self.ctrl_shift[p] >> 1) | 0x80;
                    v | 0x40
                }
            }
            0x4020..=0xFFFF => self.cartridge.as_ref().map_or(0, |c| c.read_prg(addr)),
            _ => 0,
        }
    }

    pub fn write(&mut self, addr: u16, val: u8) {
        match addr {
            0x0000..=0x1FFF => self.ram[(addr as usize) & 0x07FF] = val,
            0x2000..=0x3FFF => self.ppu.cpu_write(self.cartridge.as_mut(), addr, val),
            0x4014 => {
                let base = (val as u16) << 8;
                for i in 0..256u16 {
                    let b = self.read(base + i);
                    let idx = self.ppu.oam_addr.wrapping_add(i as u8) as usize;
                    self.ppu.oam[idx] = b;
                }
                self.dma_cycles += 513;
            }
            0x4016 => {
                self.strobe = (val & 1) != 0;
                if self.strobe || (val & 1) == 0 {
                    self.ctrl_shift[0] = Self::controller_byte(self.controllers[0]);
                    self.ctrl_shift[1] = Self::controller_byte(self.controllers[1]);
                }
            }
            0x4000..=0x4017 => self.apu.write_reg(addr, val),
            0x4020..=0xFFFF => if let Some(c) = &mut self.cartridge { c.write_prg(addr, val); },
            _ => {}
        }
    }

    pub fn read16(&mut self, addr: u16) -> u16 {
        let lo = self.read(addr) as u16;
        let hi = self.read(addr.wrapping_add(1)) as u16;
        (hi << 8) | lo
    }
}

impl Default for Bus { fn default() -> Self { Self::new() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ram_mirror_and_controller_work() {
        let mut bus = Bus::new();
        bus.write(0x0042, 0x99);
        assert_eq!(bus.read(0x0842), 0x99);

        bus.controllers[0].set(Button::A, true);
        bus.controllers[0].set(Button::Start, true);
        bus.write(0x4016, 1);
        bus.write(0x4016, 0);
        assert_eq!(bus.read(0x4016) & 1, 1); // A
        assert_eq!(bus.read(0x4016) & 1, 0); // B
        assert_eq!(bus.read(0x4016) & 1, 0); // Select
        assert_eq!(bus.read(0x4016) & 1, 1); // Start
    }
}

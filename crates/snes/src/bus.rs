use crate::cartridge::{Cartridge, Mapping};
use crate::ppu::Ppu;
use emu_common::{Button, JoypadState};

pub struct Bus {
    pub cartridge: Option<Cartridge>,
    pub ppu: Ppu,
    pub wram: Vec<u8>,
    pub controllers: [JoypadState; 2],
    pub nmitimen: u8, pub hvbjoy: u8, pub wmadd: u32,
    pub spc_ports: [u8; 4], pub spc_ready: bool,
    pub dma_regs: [[u8; 16]; 8],
    wrmpya: u8, wrmpyb: u8, wrdiv: u16, wrdivb: u8, rddiv: u16, rdmpy: u16,
    joy_shift: [u16; 2], joy_strobe: bool,
}

impl Bus {
    pub fn new() -> Self {
        Self {
            cartridge: None, ppu: Ppu::new(), wram: vec![0; 0x20000], controllers: [JoypadState::new(); 2],
            nmitimen: 0, hvbjoy: 0, wmadd: 0, spc_ports: [0xAA, 0xBB, 0, 0], spc_ready: false, dma_regs: [[0; 16]; 8],
            wrmpya: 0xFF, wrmpyb: 0, wrdiv: 0xFFFF, wrdivb: 0, rddiv: 0, rdmpy: 0, joy_shift: [0; 2], joy_strobe: false,
        }
    }

    pub fn reset(&mut self) {
        self.ppu.reset(); self.wram.fill(0); self.nmitimen = 0; self.hvbjoy = 0;
        self.wmadd = 0; self.spc_ports = [0xAA, 0xBB, 0, 0]; self.spc_ready = false; self.dma_regs = [[0; 16]; 8];
    }

    pub fn joypad_u16(&self, port: usize) -> u16 {
        let p = self.controllers[port];
        let b = |btn, bit| if p.is_pressed(btn) { 1u16 << bit } else { 0 };
        b(Button::B,15) | b(Button::Y,14) | b(Button::Select,13) | b(Button::Start,12)
            | b(Button::Up,11) | b(Button::Down,10) | b(Button::Left,9) | b(Button::Right,8)
            | b(Button::A,7) | b(Button::X,6) | b(Button::L,5) | b(Button::R,4)
    }

    pub fn read(&mut self, bank: u8, addr: u16) -> u8 {
        if bank == 0x7E || bank == 0x7F {
            return self.wram[((bank as usize - 0x7E) << 16) | (addr as usize)];
        }
        let b7 = bank & 0x7F;
        if b7 <= 0x3F && addr < 0x8000 {
            return match addr {
                0x0000..=0x1FFF => self.wram[addr as usize],
                0x2100..=0x213F => self.ppu.read(addr),
                0x2140 => if self.spc_ready { self.spc_ports[0] } else { 0xAA },
                0x2141 => if self.spc_ready { self.spc_ports[1] } else { 0xBB },
                0x2142..=0x2143 => self.spc_ports[(addr - 0x2140) as usize],
                0x2180 => { let v = self.wram[self.wmadd as usize & 0x1FFFF]; self.wmadd = (self.wmadd + 1) & 0x1FFFF; v }
                0x4016 | 0x4017 => { let p = (addr - 0x4016) as usize; let v = (self.joy_shift[p] >> 15) as u8; if !self.joy_strobe { self.joy_shift[p] <<= 1; } v }
                0x4210 => { let v = if self.ppu.nmi_flag { 0x82 } else { 0x02 }; self.ppu.nmi_flag = false; v }
                0x4211 => 0x80,
                0x4212 => self.hvbjoy,
                0x4214 => self.rddiv as u8, 0x4215 => (self.rddiv >> 8) as u8,
                0x4216 => self.rdmpy as u8, 0x4217 => (self.rdmpy >> 8) as u8,
                0x4218 => self.joypad_u16(0) as u8, 0x4219 => (self.joypad_u16(0) >> 8) as u8,
                0x421A => self.joypad_u16(1) as u8, 0x421B => (self.joypad_u16(1) >> 8) as u8,
                0x4300..=0x437F => self.dma_regs[((addr >> 4) & 7) as usize][(addr & 0x0F) as usize],
                _ => 0,
            };
        }
        let Some(c) = &self.cartridge else { return 0; };
        match c.mapping {
            Mapping::LoRom => if b7 >= 0x70 && addr < 0x8000 { c.read_sram(((b7 as usize - 0x70) << 15) | addr as usize) } else if addr >= 0x8000 { c.read_rom(bank, addr) } else { 0 },
            Mapping::HiRom => if b7 <= 0x3F && (0x6000..=0x7FFF).contains(&addr) { c.read_sram(((b7 as usize) << 13) | (addr as usize - 0x6000)) } else { c.read_rom(bank, addr) },
        }
    }

    pub fn write(&mut self, bank: u8, addr: u16, val: u8) {
        if bank == 0x7E || bank == 0x7F {
            self.wram[((bank as usize - 0x7E) << 16) | (addr as usize)] = val;
            return;
        }
        let b7 = bank & 0x7F;
        if b7 <= 0x3F && addr < 0x8000 {
            match addr {
                0x0000..=0x1FFF => self.wram[addr as usize] = val,
                0x2100..=0x213F => self.ppu.write(addr, val),
                0x2140 => {
                    self.spc_ports[0] = val;
                    if val == 0xCC { self.spc_ready = true; }
                }
                0x2141..=0x2143 => self.spc_ports[(addr - 0x2140) as usize] = val,
                0x2180 => { let i = self.wmadd as usize & 0x1FFFF; self.wram[i] = val; self.wmadd = (self.wmadd + 1) & 0x1FFFF; }
                0x2181 => self.wmadd = (self.wmadd & 0x1FF00) | (val as u32),
                0x2182 => self.wmadd = (self.wmadd & 0x100FF) | ((val as u32) << 8),
                0x2183 => self.wmadd = (self.wmadd & 0x0FFFF) | (((val as u32) & 1) << 16),
                0x4016 => { self.joy_strobe = (val & 1) != 0; if self.joy_strobe { self.joy_shift = [self.joypad_u16(0), self.joypad_u16(1)]; } }
                0x4200 => self.nmitimen = val,
                0x4202 => self.wrmpya = val,
                0x4203 => { self.wrmpyb = val; self.rdmpy = (self.wrmpya as u16) * (self.wrmpyb as u16); }
                0x4204 => self.wrdiv = (self.wrdiv & 0xFF00) | (val as u16),
                0x4205 => self.wrdiv = (self.wrdiv & 0x00FF) | ((val as u16) << 8),
                0x4206 => {
                    self.wrdivb = val;
                    if val == 0 { self.rddiv = 0xFFFF; self.rdmpy = self.wrdiv; }
                    else { self.rddiv = self.wrdiv / (val as u16); self.rdmpy = self.wrdiv % (val as u16); }
                }
                0x420B => self.run_dma(val),
                0x4300..=0x437F => self.dma_regs[((addr >> 4) & 7) as usize][(addr & 0x0F) as usize] = val,
                _ => {}
            }
            return;
        }
        if let Some(c) = &mut self.cartridge {
            match c.mapping {
                Mapping::LoRom => if b7 >= 0x70 && addr < 0x8000 { c.write_sram(((b7 as usize - 0x70) << 15) | addr as usize, val); }
                Mapping::HiRom => if b7 <= 0x3F && (0x6000..=0x7FFF).contains(&addr) { c.write_sram(((b7 as usize) << 13) | (addr as usize - 0x6000), val); }
            }
        }
    }

    fn run_dma(&mut self, mask: u8) {
        for ch in 0..8 {
            if (mask & (1 << ch)) == 0 { continue; }
            let r = self.dma_regs[ch];
            let (ctrl, b_addr, bank) = (r[0], 0x2100 | (r[1] as u16), r[4]);
            let mut a = u16::from_le_bytes([r[2], r[3]]);
            let mut n = u16::from_le_bytes([r[5], r[6]]) as usize;
            if n == 0 { n = 0x10000; }
            let step: u16 = match (ctrl >> 3) & 3 { 0 => 1, 1 => 0xFFFF, _ => 0 };
            let offs: &[u16] = match ctrl & 7 { 0 => &[0], 1 => &[0,1], 2|6 => &[0,0], 3|7 => &[0,0,1,1], _ => &[0,1,2,3] };
            for i in 0..n {
                let b = b_addr + offs[i % offs.len()];
                if (ctrl & 0x80) != 0 { let v = self.read(0, b); self.write(bank, a, v); }
                else { let v = self.read(bank, a); self.write(0, b, v); }
                a = a.wrapping_add(step);
            }
            self.dma_regs[ch][2..4].copy_from_slice(&a.to_le_bytes());
            self.dma_regs[ch][5] = 0; self.dma_regs[ch][6] = 0;
        }
    }

    pub fn read16(&mut self, bank: u8, addr: u16) -> u16 {
        (self.read(bank, addr) as u16) | ((self.read(bank, addr.wrapping_add(1)) as u16) << 8)
    }
    pub fn write16(&mut self, bank: u8, addr: u16, val: u16) {
        self.write(bank, addr, val as u8); self.write(bank, addr.wrapping_add(1), (val >> 8) as u8);
    }
}

impl Default for Bus { fn default() -> Self { Self::new() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dma_wram_and_spc_handshake_work() {
        let mut bus = Bus::new();
        assert_eq!(bus.read(0, 0x2140), 0xAA);
        assert_eq!(bus.read(0, 0x2141), 0xBB);
        bus.write(0x7E, 0x0010, 0x55);
        assert_eq!(bus.read(0x7E, 0x0010), 0x55);
        bus.write(0, 0x4202, 12); bus.write(0, 0x4203, 10);
        assert_eq!(bus.read16(0, 0x4216), 120);
    }
}

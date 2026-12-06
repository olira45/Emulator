pub mod bus;
pub mod cartridge;
pub mod cpu;
pub mod ppu;

use bus::Bus;
use cartridge::Cartridge;
use cpu::Cpu;
use emu_common::{Console, JoypadState, RomError, SystemKind};
use ppu::{SCREEN_HEIGHT, SCREEN_WIDTH};

pub struct Snes { pub bus: Bus, pub cpu: Cpu }

impl Snes {
    pub fn new() -> Self { Self { bus: Bus::new(), cpu: Cpu::new() } }
}

impl Default for Snes { fn default() -> Self { Self::new() } }

impl Console for Snes {
    fn system(&self) -> SystemKind { SystemKind::Snes }
    fn screen_width(&self) -> usize { SCREEN_WIDTH }
    fn screen_height(&self) -> usize { SCREEN_HEIGHT }

    fn load_rom(&mut self, rom: &[u8]) -> Result<(), RomError> {
        let cart = Cartridge::from_bytes(rom)?;
        self.bus.cartridge = Some(cart);
        self.reset();
        Ok(())
    }

    fn reset(&mut self) { self.bus.reset(); self.cpu.reset(&mut self.bus); }

    fn step_frame(&mut self) {
        for _ in 0..262 {
            let mut cyc = 0u32;
            while cyc < 170 { cyc += self.cpu.step(&mut self.bus); }
            let vb = self.bus.ppu.step_scanline();
            self.bus.hvbjoy = if self.bus.ppu.scanline >= SCREEN_HEIGHT as u16 { 0x80 } else { 0 };
            if vb && (self.bus.nmitimen & 0x80) != 0 { self.cpu.nmi(&mut self.bus); }
            if vb { break; }
        }
    }

    fn frame_buffer(&self) -> &[u8] { &self.bus.ppu.frame_buf }
    fn drain_audio_samples(&mut self, _out: &mut Vec<f32>) {}
    fn set_input(&mut self, port: usize, state: JoypadState) { if port < 2 { self.bus.controllers[port] = state; } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn runs_mini_snes_rom_end_to_end() {
        let mut rom = vec![0u8; 0x8000];
        rom[0x7FC0..0x7FC4].copy_from_slice(b"TEST");
        rom[0x7FDC..0x7FE0].copy_from_slice(&[0xFF, 0xFF, 0x00, 0x00]);
        rom[0x7FFD] = 0x80; // Reset -> $8000
        let code = [0xA9,0x0F,0x8D,0x00,0x21, 0x9C,0x21,0x21, 0xA9,0x1F,0x8D,0x22,0x21, 0xA9,0x00,0x8D,0x22,0x21, 0x4C,0x12,0x80];
        rom[0..code.len()].copy_from_slice(&code);
        let mut snes = Snes::new();
        snes.load_rom(&rom).unwrap();
        snes.step_frame();
        assert_eq!(&snes.frame_buffer()[0..4], &[255, 0, 0, 255]);
    }
}

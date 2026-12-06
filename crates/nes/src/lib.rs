pub mod apu;
pub mod bus;
pub mod cartridge;
pub mod cpu;
pub mod ppu;

use bus::Bus;
use cartridge::Cartridge;
use cpu::Cpu;
use emu_common::{Console, JoypadState, RomError, SystemKind};
use ppu::{SCREEN_HEIGHT, SCREEN_WIDTH};

pub struct Nes { pub bus: Bus, pub cpu: Cpu }

impl Nes {
    pub fn new() -> Self { Self { bus: Bus::new(), cpu: Cpu::new() } }
}

impl Default for Nes { fn default() -> Self { Self::new() } }

impl Console for Nes {
    fn system(&self) -> SystemKind { SystemKind::Nes }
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
        let mut ran = 0u32;
        loop {
            let cyc = if self.bus.dma_cycles > 0 {
                let d = self.bus.dma_cycles; self.bus.dma_cycles = 0; d
            } else if self.bus.ppu.nmi_requested {
                self.bus.ppu.nmi_requested = false; self.cpu.nmi(&mut self.bus)
            } else {
                self.cpu.step(&mut self.bus)
            };
            self.bus.apu.step(cyc);
            ran += cyc;
            if self.bus.ppu.step(self.bus.cartridge.as_ref(), cyc * 3) || ran >= 30_000 { break; }
        }
    }

    fn frame_buffer(&self) -> &[u8] { &self.bus.ppu.frame_buf }
    fn drain_audio_samples(&mut self, out: &mut Vec<f32>) { self.bus.apu.drain_samples(out); }
    fn set_input(&mut self, port: usize, state: JoypadState) { if port < 2 { self.bus.controllers[port] = state; } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn runs_mini_nes_rom_end_to_end() {
        let mut rom = vec![0u8; 16 + 16384 + 8192];
        rom[0..4].copy_from_slice(b"NES\x1a"); rom[4] = 1; rom[5] = 1;
        rom[16 + 0x3FFC] = 0x00; rom[16 + 0x3FFD] = 0x80; // Reset -> $8000
        let code = [0xA9,0x3F,0x8D,0x06,0x20, 0xA9,0x00,0x8D,0x06,0x20, 0xA9,0x16,0x8D,0x07,0x20, 0x4C,0x0F,0x80];
        rom[16..16 + code.len()].copy_from_slice(&code);
        let mut nes = Nes::new();
        nes.load_rom(&rom).unwrap();
        nes.step_frame();
        assert_eq!(&nes.frame_buffer()[0..4], &[0xC7, 0x2E, 0x00, 255]);
    }
}

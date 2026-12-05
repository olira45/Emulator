pub mod apu;
pub mod bus;
pub mod cartridge;
pub mod cgb;
pub mod cpu;
pub mod ppu;

use bus::Bus;
use cartridge::Cartridge;
use cpu::Cpu;
use emu_common::{Console, JoypadState, RomError, SystemKind};
use ppu::{Ppu, SCREEN_HEIGHT, SCREEN_WIDTH};

pub struct GameBoy { pub bus: Bus, pub cpu: Cpu, pub ppu: Ppu }

impl GameBoy {
    pub fn new() -> Self { Self { bus: Bus::new(), cpu: Cpu::new(), ppu: Ppu::new() } }
    pub fn rom_title(&self) -> Option<&str> { self.bus.cartridge.as_ref().map(|c| c.title.as_str()) }
    pub fn serial_output(&self) -> &[u8] { &self.bus.serial_out }
}

impl Default for GameBoy { fn default() -> Self { Self::new() } }

impl Console for GameBoy {
    fn system(&self) -> SystemKind { if self.bus.is_cgb() { SystemKind::Gbc } else { SystemKind::Gb } }
    fn screen_width(&self) -> usize { SCREEN_WIDTH }
    fn screen_height(&self) -> usize { SCREEN_HEIGHT }
    fn load_rom(&mut self, rom: &[u8]) -> Result<(), RomError> {
        let cart = Cartridge::from_bytes(rom)?;
        self.bus.cartridge = Some(cart);
        self.reset();
        Ok(())
    }
    fn reset(&mut self) {
        self.bus.reset();
        self.cpu = Cpu::new();
        if self.bus.is_cgb() {
            self.cpu.a = 0x11; self.cpu.f = 0x80; self.cpu.b = 0; self.cpu.c = 0;
            self.cpu.d = 0xFF; self.cpu.e = 0x56; self.cpu.h = 0; self.cpu.l = 0x0D;
        }
        self.ppu.reset();
    }
    fn step_frame(&mut self) {
        let mut cycles_ran = 0u32;
        loop {
            let cpu_cycles = self.cpu.step(&mut self.bus);
            self.bus.step_timer(cpu_cycles);
            let ppu_cycles = if self.bus.cgb.double_speed { cpu_cycles / 2 } else { cpu_cycles };
            self.bus.apu.step(ppu_cycles);
            cycles_ran += ppu_cycles;
            if self.ppu.step(&mut self.bus, ppu_cycles) || cycles_ran >= 70_248 { break; }
        }
    }
    fn frame_buffer(&self) -> &[u8] { &self.ppu.frame_buf }
    fn drain_audio_samples(&mut self, out: &mut Vec<f32>) { self.bus.apu.drain_samples(out); }
    fn set_input(&mut self, port: usize, state: JoypadState) { if port == 0 { self.bus.joypad = state; } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cgb_sets_register_a_to_11() {
        let mut rom = vec![0u8; 0x8000];
        rom[0x0143] = 0xC0;
        let mut gb = GameBoy::new();
        gb.load_rom(&rom).unwrap();
        assert_eq!(gb.cpu.a, 0x11);
    }
}

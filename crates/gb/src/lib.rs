pub mod cgb;
pub mod apu;
pub mod bus;
pub mod cartridge;
pub mod cpu;
pub mod ppu;

use bus::Bus;
use cartridge::Cartridge;
use cpu::Cpu;
use emu_common::{Console, JoypadState, RomError, SystemKind};
use ppu::{Ppu, SCREEN_HEIGHT, SCREEN_WIDTH};

pub struct GameBoy {
    pub bus: Bus,
    pub cpu: Cpu,
    pub ppu: Ppu,
}

impl GameBoy {
    pub fn new() -> Self {
        Self {
            bus: Bus::new(),
            cpu: Cpu::new(),
            ppu: Ppu::new(),
        }
    }

    pub fn rom_title(&self) -> Option<&str> {
        self.bus.cartridge.as_ref().map(|c| c.title.as_str())
    }

    pub fn serial_output(&self) -> &[u8] {
        &self.bus.serial_out
    }
}

impl Default for GameBoy {
    fn default() -> Self {
        Self::new()
    }
}

impl Console for GameBoy {
    fn system(&self) -> SystemKind {
        if self.bus.cartridge.as_ref().is_some_and(|c| c.is_cgb) {
            SystemKind::Gbc
        } else {
            SystemKind::Gb
        }
    }

    fn screen_width(&self) -> usize {
        SCREEN_WIDTH
    }

    fn screen_height(&self) -> usize {
        SCREEN_HEIGHT
    }

    fn load_rom(&mut self, rom: &[u8]) -> Result<(), RomError> {
        let cart = Cartridge::from_bytes(rom)?;
        self.reset();
        self.bus.cartridge = Some(cart);
        Ok(())
    }

    fn reset(&mut self) {
        self.bus.reset();
        self.cpu = Cpu::new();
        self.ppu.reset();
    }

    fn step_frame(&mut self) {
        let mut cycles_ran = 0u32;
        loop {
            let cycles = self.cpu.step(&mut self.bus);
            self.bus.step_timer(cycles);
            self.bus.apu.step(cycles);
            cycles_ran += cycles;
            if self.ppu.step(&mut self.bus, cycles) || cycles_ran >= 70_248 {
                break;
            }
        }
    }

    fn frame_buffer(&self) -> &[u8] {
        &self.ppu.frame_buf
    }

    fn drain_audio_samples(&mut self, out: &mut Vec<f32>) {
        self.bus.apu.drain_samples(out);
    }

    fn set_input(&mut self, port: usize, state: JoypadState) {
        if port == 0 {
            self.bus.joypad = state;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_real_mini_rom_end_to_end() {
        let mut rom = vec![0u8; 0x8000];
        rom[0x0134..0x013B].copy_from_slice(b"TESTROM");

        let code = [
            0x3E, 0xFF, 0x21, 0x10, 0x80, 0x22, 0x77,
            0x3E, 0x01, 0xEA, 0x00, 0x98,
            0x3E, 0xE4, 0xE0, 0x47,
            0x18, 0xFE,
        ];
        rom[0x0100..0x0100 + code.len()].copy_from_slice(&code);

        let mut gb = GameBoy::new();
        gb.load_rom(&rom).unwrap();
        assert_eq!(gb.rom_title(), Some("TESTROM"));

        gb.step_frame();
        assert_eq!(&gb.frame_buffer()[0..4], &[15, 56, 15, 255]);

        let mut audio = Vec::new();
        gb.drain_audio_samples(&mut audio);
        assert!(!audio.is_empty());
    }
}

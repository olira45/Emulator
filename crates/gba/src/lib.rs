pub mod bus;
pub mod cartridge;
pub mod cpu;
pub mod ppu;

use bus::Bus;
use cartridge::Cartridge;
use cpu::Cpu;
use emu_common::{Console, JoypadState, RomError, SystemKind};
use ppu::{SCREEN_HEIGHT, SCREEN_WIDTH};

pub struct Gba {
    pub bus: Bus,
    pub cpu: Cpu,
}

impl Gba {
    pub fn new() -> Self {
        Self {
            bus: Bus::new(),
            cpu: Cpu::new(),
        }
    }
}

impl Default for Gba {
    fn default() -> Self {
        Self::new()
    }
}

impl Console for Gba {
    fn system(&self) -> SystemKind {
        SystemKind::Gba
    }

    fn screen_width(&self) -> usize {
        SCREEN_WIDTH
    }

    fn screen_height(&self) -> usize {
        SCREEN_HEIGHT
    }

    fn load_rom(&mut self, rom: &[u8]) -> Result<(), RomError> {
        let cart = Cartridge::from_bytes(rom)?;
        self.bus.cartridge = Some(cart);
        self.reset();
        Ok(())
    }

    fn reset(&mut self) {
        self.bus.reset();
        self.cpu.reset();
    }

    fn step_frame(&mut self) {
        // 228 scanlines total (160 visible + 68 vblank)
        for _ in 0..228 {
            let mut cyc = 0u32;
            // ~1232 CPU cycles per scanline at 16.78 MHz
            while cyc < 1232 {
                cyc += self.cpu.step(&mut self.bus);
            }
            let (frame_done, vblank_irq) = self.bus.ppu.step_scanline();
            if vblank_irq {
                self.bus.interrupt_flags |= 0x0001;
            }
            if frame_done {
                break;
            }
        }
    }

    fn frame_buffer(&self) -> &[u8] {
        &self.bus.ppu.frame_buf
    }

    fn drain_audio_samples(&mut self, _out: &mut Vec<f32>) {}

    fn set_input(&mut self, port: usize, state: JoypadState) {
        if port == 0 {
            self.bus.joypad = state;
        }
    }
}

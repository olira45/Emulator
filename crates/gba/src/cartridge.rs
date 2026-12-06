use emu_common::RomError;

pub struct Cartridge { pub rom: Vec<u8>, pub sram: Vec<u8>, pub title: String }

impl Cartridge {
    pub fn from_bytes(rom: &[u8]) -> Result<Self, RomError> {
        if rom.len() < 0xC0 { return Err(RomError::TooSmall); }
        let title = rom[0xA0..0xAC].iter().take_while(|&&b| b != 0)
            .filter(|b| b.is_ascii_graphic() || **b == b' ')
            .map(|&b| b as char).collect::<String>().trim().to_string();
        Ok(Self { rom: rom.to_vec(), sram: vec![0xFF; 0x10000], title })
    }
    pub fn read8(&self, off: usize) -> u8 { if off < self.rom.len() { self.rom[off] } else { ((off >> 1) & 0xFF) as u8 } }
    pub fn read16(&self, off: usize) -> u16 { let a = off & !1; u16::from_le_bytes([self.read8(a), self.read8(a + 1)]) }
    pub fn read32(&self, off: usize) -> u32 { let a = off & !3; u32::from_le_bytes([self.read8(a), self.read8(a + 1), self.read8(a + 2), self.read8(a + 3)]) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loads_gba_header() {
        let mut rom = vec![0u8; 0x200];
        rom[0xA0..0xAA].copy_from_slice(b"METROID4  ");
        let cart = Cartridge::from_bytes(&rom).unwrap();
        assert_eq!(cart.title, "METROID4");
    }
}

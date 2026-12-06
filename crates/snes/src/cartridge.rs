use emu_common::RomError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mapping { LoRom, HiRom }

pub struct Cartridge { pub rom: Vec<u8>, pub sram: Vec<u8>, pub title: String, pub mapping: Mapping }

impl Cartridge {
    pub fn from_bytes(raw: &[u8]) -> Result<Self, RomError> {
        let rom = if raw.len() % 1024 == 512 && raw.len() > 512 { &raw[512..] } else { raw };
        if rom.len() < 0x8000 { return Err(RomError::TooSmall); }
        let lo = Self::score(rom, 0x7FC0, false);
        let hi = if rom.len() >= 0x10000 { Self::score(rom, 0xFFC0, true) } else { -100 };
        let mapping = if hi > lo { Mapping::HiRom } else { Mapping::LoRom };
        let off = if mapping == Mapping::HiRom { 0xFFC0 } else { 0x7FC0 };
        let title = rom[off..off + 21].iter().filter(|b| b.is_ascii_graphic() || **b == b' ')
            .map(|&b| b as char).collect::<String>().trim().to_string();
        let sc = rom[off + 0x18];
        let sram_len = if sc > 0 && sc <= 8 { 1024usize << sc } else { 0 };
        Ok(Self { rom: rom.to_vec(), sram: vec![0; sram_len], title, mapping })
    }

    fn score(rom: &[u8], off: usize, is_hi: bool) -> i32 {
        if rom.len() < off + 0x40 { return -100; }
        let mut s = 0;
        let comp = u16::from_le_bytes([rom[off + 0x1C], rom[off + 0x1D]]);
        let csum = u16::from_le_bytes([rom[off + 0x1E], rom[off + 0x1F]]);
        if (comp ^ csum) == 0xFFFF { s += 8; }
        let m = rom[off + 0x15] & 0x0F;
        if (is_hi && (m == 1 || m == 5)) || (!is_hi && (m == 0 || m == 2)) { s += 4; }
        if u16::from_le_bytes([rom[off + 0x3C], rom[off + 0x3D]]) >= 0x8000 { s += 2; }
        s
    }

    pub fn read_rom(&self, bank: u8, addr: u16) -> u8 {
        let idx = match self.mapping {
            Mapping::LoRom => ((bank as usize & 0x7F) * 0x8000) + ((addr as usize) & 0x7FFF),
            Mapping::HiRom => ((bank as usize & 0x3F) * 0x10000) + (addr as usize),
        };
        self.rom[idx % self.rom.len()]
    }

    pub fn read_sram(&self, idx: usize) -> u8 { if self.sram.is_empty() { 0 } else { self.sram[idx % self.sram.len()] } }
    pub fn write_sram(&mut self, idx: usize, val: u8) { if !self.sram.is_empty() { let n = self.sram.len(); self.sram[idx % n] = val; } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detects_lorom_and_strips_smc_header() {
        let mut raw = vec![0u8; 512 + 0x8000];
        let off = 512 + 0x7FC0;
        raw[off..off + 11].copy_from_slice(b"SUPER MARIO");
        raw[off + 0x1C..off + 0x20].copy_from_slice(&[0xFF, 0xFF, 0x00, 0x00]);
        raw[off + 0x3D] = 0x80;
        let cart = Cartridge::from_bytes(&raw).unwrap();
        assert_eq!(cart.mapping, Mapping::LoRom);
        assert_eq!(cart.title, "SUPER MARIO");
    }
}

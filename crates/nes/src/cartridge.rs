use emu_common::RomError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mirroring { Horizontal, Vertical, OneScreenLow, OneScreenHigh }

pub struct Cartridge {
    pub prg_rom: Vec<u8>,
    pub chr: Vec<u8>,
    pub chr_ram: bool,
    pub prg_ram: Vec<u8>,
    pub mapper: u8,
    pub mirroring: Mirroring,
    prg_bank: usize,
    chr_bank: usize,
    chr_bank1: usize,
    mmc1_shift: u8,
    mmc1_ctrl: u8,
}

impl Cartridge {
    pub fn from_bytes(rom: &[u8]) -> Result<Self, RomError> {
        if rom.len() < 16 { return Err(RomError::TooSmall); }
        if &rom[0..4] != b"NES\x1a" { return Err(RomError::InvalidHeader("Not an iNES .nes file")); }

        let prg_banks = rom[4] as usize;
        let chr_banks = rom[5] as usize;
        let mapper = (rom[6] >> 4) | (rom[7] & 0xF0);
        if mapper > 3 { return Err(RomError::UnsupportedMapper(mapper as u16)); }

        let mirroring = if (rom[6] & 0x01) != 0 { Mirroring::Vertical } else { Mirroring::Horizontal };
        let trainer = if (rom[6] & 0x04) != 0 { 512 } else { 0 };
        let prg_start = 16 + trainer;
        let prg_len = (prg_banks.max(1)) * 16384;
        if rom.len() < prg_start + prg_len { return Err(RomError::TooSmall); }

        let prg_rom = rom[prg_start..prg_start + prg_len].to_vec();
        let chr_start = prg_start + prg_len;
        let (chr, chr_ram) = if chr_banks == 0 {
            (vec![0; 8192], true)
        } else {
            let chr_len = chr_banks * 8192;
            if rom.len() < chr_start + chr_len { return Err(RomError::TooSmall); }
            (rom[chr_start..chr_start + chr_len].to_vec(), false)
        };

        Ok(Self {
            prg_rom, chr, chr_ram, prg_ram: vec![0; 8192], mapper, mirroring,
            prg_bank: 0, chr_bank: 0, chr_bank1: 0, mmc1_shift: 0x10, mmc1_ctrl: 0x0C,
        })
    }

    pub fn read_prg(&self, addr: u16) -> u8 {
        if (0x6000..=0x7FFF).contains(&addr) { return self.prg_ram[(addr - 0x6000) as usize]; }
        if addr < 0x8000 { return 0; }
        let banks = (self.prg_rom.len() / 0x4000).max(1);
        let off = match self.mapper {
            2 => if addr < 0xC000 { (self.prg_bank % banks) * 0x4000 + (addr as usize - 0x8000) }
                 else { (banks - 1) * 0x4000 + (addr as usize - 0xC000) },
            1 => match (self.mmc1_ctrl >> 2) & 3 {
                0 | 1 => ((self.prg_bank >> 1) % (banks / 2).max(1)) * 0x8000 + (addr as usize - 0x8000),
                2 => if addr < 0xC000 { addr as usize - 0x8000 } else { (self.prg_bank % banks) * 0x4000 + (addr as usize - 0xC000) },
                _ => if addr < 0xC000 { (self.prg_bank % banks) * 0x4000 + (addr as usize - 0x8000) } else { (banks - 1) * 0x4000 + (addr as usize - 0xC000) },
            },
            _ => (addr as usize - 0x8000) % self.prg_rom.len(),
        };
        self.prg_rom[off]
    }

    pub fn write_prg(&mut self, addr: u16, val: u8) {
        if (0x6000..=0x7FFF).contains(&addr) { self.prg_ram[(addr - 0x6000) as usize] = val; return; }
        if addr < 0x8000 { return; }
        match self.mapper {
            2 => self.prg_bank = (val & 0x0F) as usize,
            3 => self.chr_bank = (val & 0x03) as usize,
            1 => {
                if (val & 0x80) != 0 { self.mmc1_shift = 0x10; self.mmc1_ctrl |= 0x0C; return; }
                let done = (self.mmc1_shift & 1) != 0;
                self.mmc1_shift = (self.mmc1_shift >> 1) | ((val & 1) << 4);
                if done {
                    let reg = self.mmc1_shift & 0x1F;
                    self.mmc1_shift = 0x10;
                    match addr {
                        0x8000..=0x9FFF => {
                            self.mmc1_ctrl = reg;
                            self.mirroring = match reg & 3 {
                                0 => Mirroring::OneScreenLow, 1 => Mirroring::OneScreenHigh,
                                2 => Mirroring::Vertical, _ => Mirroring::Horizontal,
                            };
                        }
                        0xA000..=0xBFFF => self.chr_bank = reg as usize,
                        0xC000..=0xDFFF => self.chr_bank1 = reg as usize,
                        _ => self.prg_bank = (reg & 0x0F) as usize,
                    }
                }
            }
            _ => {}
        }
    }

    pub fn read_chr(&self, addr: u16) -> u8 {
        if self.mapper == 1 && (self.mmc1_ctrl & 0x10) != 0 {
            let banks = (self.chr.len() / 0x1000).max(1);
            let b = if addr < 0x1000 { self.chr_bank } else { self.chr_bank1 };
            return self.chr[(b % banks) * 0x1000 + (addr as usize & 0x0FFF)];
        }
        let banks = (self.chr.len() / 0x2000).max(1);
        let b = if self.mapper == 1 { self.chr_bank >> 1 } else { self.chr_bank };
        self.chr[(b % banks) * 0x2000 + (addr as usize & 0x1FFF)]
    }

    pub fn write_chr(&mut self, addr: u16, val: u8) {
        if self.chr_ram { self.chr[(addr as usize) & 0x1FFF] = val; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_nrom_ines_header() {
        let mut rom = vec![0u8; 16 + 16384 + 8192];
        rom[0..4].copy_from_slice(b"NES\x1a");
        rom[4] = 1; rom[5] = 1; rom[6] = 0x01; // 16K PRG, 8K CHR, Vertical
        rom[16] = 0xEA; // NOP at 0x8000
        let cart = Cartridge::from_bytes(&rom).unwrap();
        assert_eq!(cart.mirroring, Mirroring::Vertical);
        assert_eq!(cart.read_prg(0x8000), 0xEA);
        assert_eq!(cart.read_prg(0xC000), 0xEA); // 16K mirrors at 0xC000
    }
}

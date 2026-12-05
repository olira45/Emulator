use emu_common::RomError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapperKind {
    RomOnly,
    Mbc1,
    Mbc2,
    Mbc3,
    Mbc5,
}

pub struct Cartridge {
    rom: Vec<u8>,
    ram: Vec<u8>,
    pub title: String,
    pub mapper: MapperKind,
    pub is_cgb: bool,
    rom_bank: usize,
    ram_bank: usize,
    ram_enabled: bool,
}

impl Cartridge {
    pub fn from_bytes(rom: &[u8]) -> Result<Self, RomError> {
        if rom.len() < 0x0150 {
            return Err(RomError::TooSmall);
        }

        let mapper = match rom[0x0147] {
            0x00 => MapperKind::RomOnly,
            0x01..=0x03 => MapperKind::Mbc1,
            0x05..=0x06 => MapperKind::Mbc2,
            0x0F..=0x13 => MapperKind::Mbc3,
            0x19..=0x1E => MapperKind::Mbc5,
            other => return Err(RomError::UnsupportedMapper(other as u16)),
        };

        let cgb_flag = rom[0x0143];
        let is_cgb = cgb_flag == 0x80 || cgb_flag == 0xC0;
        let title_end = if is_cgb { 0x0143 } else { 0x0144 };
        let title: String = rom[0x0134..title_end]
            .iter()
            .take_while(|&&b| b != 0)
            .filter(|b| b.is_ascii_graphic() || **b == b' ')
            .map(|&b| b as char)
            .collect::<String>()
            .trim()
            .to_string();

        let ram_bytes = match rom[0x0149] {
            0x02 => 8 * 1024,
            0x03 => 32 * 1024,
            0x04 => 128 * 1024,
            0x05 => 64 * 1024,
            _ => 0,
        };

        Ok(Self {
            rom: rom.to_vec(),
            ram: vec![0; ram_bytes],
            title,
            mapper,
            is_cgb,
            rom_bank: 1,
            ram_bank: 0,
            ram_enabled: false,
        })
    }

    pub fn read_rom(&self, addr: u16) -> u8 {
        let index = match addr {
            0x0000..=0x3FFF => addr as usize,
            0x4000..=0x7FFF => {
                let bank = self.rom_bank.max(1);
                bank * 0x4000 + (addr as usize - 0x4000)
            }
            _ => return 0xFF,
        };
        self.rom.get(index).copied().unwrap_or(0xFF)
    }

    pub fn write_rom_control(&mut self, addr: u16, val: u8) {
        if self.mapper == MapperKind::RomOnly {
            return;
        }
        match addr {
            0x0000..=0x1FFF => self.ram_enabled = (val & 0x0F) == 0x0A,
            0x2000..=0x3FFF => {
                self.rom_bank = match self.mapper {
                    MapperKind::Mbc1 => (val & 0x1F).max(1) as usize,
                    MapperKind::Mbc5 => (val as usize).max(1),
                    _ => (val & 0x7F).max(1) as usize,
                };
            }
            0x4000..=0x5FFF => self.ram_bank = (val & 0x0F) as usize,
            _ => {}
        }
    }

    pub fn read_ram(&self, addr: u16) -> u8 {
        if !self.ram_enabled || self.ram.is_empty() {
            return 0xFF;
        }
        let offset = self.ram_bank * 0x2000 + (addr as usize - 0xA000);
        self.ram.get(offset).copied().unwrap_or(0xFF)
    }

    pub fn write_ram(&mut self, addr: u16, val: u8) {
        if !self.ram_enabled || self.ram.is_empty() {
            return;
        }
        let offset = self.ram_bank * 0x2000 + (addr as usize - 0xA000);
        if let Some(cell) = self.ram.get_mut(offset) {
            *cell = val;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_title_and_mapper() {
        let mut fake_rom = vec![0u8; 0x8000];
        fake_rom[0x0134..0x013A].copy_from_slice(b"TETRIS");
        fake_rom[0x0147] = 0x01; // MBC1
        fake_rom[0x0149] = 0x02; // 8 KiB save RAM

        let cart = Cartridge::from_bytes(&fake_rom).unwrap();
        assert_eq!(cart.title, "TETRIS");
        assert_eq!(cart.mapper, MapperKind::Mbc1);
        assert!(!cart.is_cgb);
    }

    #[test]
    fn rejects_tiny_file() {
        let tiny = vec![0u8; 100];
        assert_eq!(Cartridge::from_bytes(&tiny).err(), Some(RomError::TooSmall));
    }
}

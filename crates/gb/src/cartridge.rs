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
        if rom.len() < 0x0150 { return Err(RomError::TooSmall); }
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
            .iter().take_while(|&&b| b != 0)
            .filter(|b| b.is_ascii_graphic() || **b == b' ')
            .map(|&b| b as char).collect::<String>().trim().to_string();
        let ram_bytes = match rom[0x0149] {
            0x02 => 8 * 1024, 0x03 => 32 * 1024, 0x04 => 128 * 1024, 0x05 => 64 * 1024, _ => 0,
        };
        Ok(Self { rom: rom.to_vec(), ram: vec![0; ram_bytes], title, mapper, is_cgb, rom_bank: 1, ram_bank: 0, ram_enabled: false })
    }

    pub fn read_rom(&self, addr: u16) -> u8 {
        let banks = (self.rom.len() / 0x4000).max(1);
        let index = match addr {
            0x0000..=0x3FFF => addr as usize,
            0x4000..=0x7FFF => {
                let bank = if self.mapper == MapperKind::Mbc5 { self.rom_bank % banks } else { self.rom_bank.max(1) % banks };
                bank * 0x4000 + (addr as usize - 0x4000)
            }
            _ => return 0xFF,
        };
        self.rom.get(index).copied().unwrap_or(0xFF)
    }

    pub fn write_rom_control(&mut self, addr: u16, val: u8) {
        if self.mapper == MapperKind::RomOnly { return; }
        match addr {
            0x0000..=0x1FFF => self.ram_enabled = (val & 0x0F) == 0x0A,
            0x2000..=0x2FFF => self.rom_bank = match self.mapper {
                MapperKind::Mbc5 => (self.rom_bank & 0x100) | (val as usize),
                MapperKind::Mbc1 => (self.rom_bank & 0x60) | ((val & 0x1F).max(1) as usize),
                _ => (val & 0x7F).max(1) as usize,
            },
            0x3000..=0x3FFF => self.rom_bank = match self.mapper {
                MapperKind::Mbc5 => (self.rom_bank & 0xFF) | (((val & 0x01) as usize) << 8),
                MapperKind::Mbc1 => (self.rom_bank & 0x60) | ((val & 0x1F).max(1) as usize),
                _ => (val & 0x7F).max(1) as usize,
            },
            0x4000..=0x5FFF => {
                if self.mapper == MapperKind::Mbc1 {
                    self.rom_bank = (self.rom_bank & 0x1F) | (((val & 0x03) as usize) << 5);
                }
                self.ram_bank = (val & 0x0F) as usize;
            }
            _ => {}
        }
    }

    pub fn read_ram(&self, addr: u16) -> u8 {
        if !self.ram_enabled { return 0xFF; }
        if self.mapper == MapperKind::Mbc3 && self.ram_bank >= 0x08 { return 0x00; }
        if self.ram.is_empty() { return 0xFF; }
        let banks = (self.ram.len() / 0x2000).max(1);
        let offset = (self.ram_bank % banks) * 0x2000 + (addr as usize - 0xA000);
        self.ram.get(offset).copied().unwrap_or(0xFF)
    }

    pub fn write_ram(&mut self, addr: u16, val: u8) {
        if !self.ram_enabled || self.ram.is_empty() { return; }
        if self.mapper == MapperKind::Mbc3 && self.ram_bank >= 0x08 { return; }
        let banks = (self.ram.len() / 0x2000).max(1);
        let offset = (self.ram_bank % banks) * 0x2000 + (addr as usize - 0xA000);
        if let Some(cell) = self.ram.get_mut(offset) { *cell = val; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mbc5_keeps_bank_when_writing_3000() {
        let mut rom = vec![0u8; 64 * 0x4000];
        rom[0x0147] = 0x1B; // MBC5+RAM+BATTERY
        rom[5 * 0x4000] = 0x77;
        let mut cart = Cartridge::from_bytes(&rom).unwrap();
        cart.write_rom_control(0x2000, 5);
        cart.write_rom_control(0x3000, 0);
        assert_eq!(cart.read_rom(0x4000), 0x77);
    }
}

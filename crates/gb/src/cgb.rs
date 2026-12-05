pub struct CgbState {
    pub wram_banks: [[u8; 0x1000]; 7],
    pub wram_bank: usize,
    pub vram_bank1: [u8; 0x2000],
    pub vram_bank: usize,
    pub bg_pal: [u8; 64],
    pub obj_pal: [u8; 64],
    pub bg_spec: u8,
    pub obj_spec: u8,
    pub double_speed: bool,
    pub speed_armed: bool,
    pub pal_writes: u32,
}

impl CgbState {
    pub fn new() -> Self {
        Self {
            wram_banks: [[0; 0x1000]; 7],
            wram_bank: 1,
            vram_bank1: [0; 0x2000],
            vram_bank: 0,
            bg_pal: [0xFF,0x7F, 0xD6,0x5A, 0x4A,0x29, 0x00,0x00].repeat(8).try_into().unwrap(),
            obj_pal: [0xFF,0x7F, 0xD6,0x5A, 0x4A,0x29, 0x00,0x00].repeat(8).try_into().unwrap(),
            bg_spec: 0,
            obj_spec: 0,
            double_speed: false,
            speed_armed: false,
            pal_writes: 0,
        }
    }

    pub fn read_pal(pal: &[u8; 64], spec: u8) -> u8 {
        pal[(spec & 0x3F) as usize]
    }

    pub fn write_pal(pal: &mut [u8; 64], spec: &mut u8, val: u8) {
        pal[(*spec & 0x3F) as usize] = val;
        if (*spec & 0x80) != 0 {
            let next = ((*spec & 0x3F).wrapping_add(1)) & 0x3F;
            *spec = (*spec & 0x80) | next;
        }
    }

    pub fn color(pal: &[u8; 64], palette_id: usize, color_id: usize) -> [u8; 4] {
        let base = (palette_id & 7) * 8 + (color_id & 3) * 2;
        let rgb = u16::from_le_bytes([pal[base], pal[base + 1]]);
        let r = ((rgb & 0x1F) * 255 / 31) as u8;
        let g = (((rgb >> 5) & 0x1F) * 255 / 31) as u8;
        let b = (((rgb >> 10) & 0x1F) * 255 / 31) as u8;
        [r, g, b, 255]
    }
}

impl Default for CgbState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_cgb_color_and_auto_increments() {
        let mut cgb = CgbState::new();
        cgb.bg_spec = 0x80; // Palette 0, color 0, auto-increment ON
        CgbState::write_pal(&mut cgb.bg_pal, &mut cgb.bg_spec, 0xE0);
        CgbState::write_pal(&mut cgb.bg_pal, &mut cgb.bg_spec, 0x03); // Pure green (G=31)

        assert_eq!(cgb.bg_spec, 0x82);
        assert_eq!(CgbState::color(&cgb.bg_pal, 0, 0), [0, 255, 0, 255]);
    }
}

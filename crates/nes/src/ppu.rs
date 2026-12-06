use crate::cartridge::{Cartridge, Mirroring};

pub const SCREEN_WIDTH: usize = 256;
pub const SCREEN_HEIGHT: usize = 240;

const NES_PALETTE: [u32; 64] = [
    0x626262, 0x001FB2, 0x2404C8, 0x5200B2, 0x730076, 0x800024, 0x730B00, 0x522800,
    0x244400, 0x005700, 0x005C00, 0x005324, 0x003C76, 0x000000, 0x000000, 0x000000,
    0xABABAB, 0x0D57FF, 0x4B30FF, 0x8A13FF, 0xBC08D6, 0xD21269, 0xC72E00, 0x9D5400,
    0x607B00, 0x209800, 0x00A300, 0x009942, 0x007DB4, 0x000000, 0x000000, 0x000000,
    0xFFFFFF, 0x53AEFF, 0x9085FF, 0xD365FF, 0xFF57FF, 0xFF5DCF, 0xFF7757, 0xFA9E00,
    0xBDC700, 0x7AE700, 0x43F611, 0x26EF7E, 0x2CD5F6, 0x4E4E4E, 0x000000, 0x000000,
    0xFFFFFF, 0xB6E1FF, 0xCED1FF, 0xE9C3FF, 0xFFBCFF, 0xFFBDF4, 0xFFC6C3, 0xFFD59A,
    0xE9E681, 0xCEF481, 0xB6FB9A, 0xA9F9C3, 0xA9F0F4, 0xB8B8B8, 0x000000, 0x000000,
];

pub struct Ppu {
    pub frame_buf: Vec<u8>,
    pub vram: [u8; 2048],
    pub palette_ram: [u8; 32],
    pub oam: [u8; 256],
    pub ctrl: u8,
    pub mask: u8,
    pub status: u8,
    pub oam_addr: u8,
    pub v: u16,
    pub t: u16,
    pub fine_x: u8,
    pub w: bool,
    read_buf: u8,
    scanline: i16,
    dot: u16,
    pub nmi_requested: bool,
}

impl Ppu {
    pub fn new() -> Self {
        Self {
            frame_buf: vec![0; SCREEN_WIDTH * SCREEN_HEIGHT * 4],
            vram: [0; 2048], palette_ram: [0; 32], oam: [0; 256],
            ctrl: 0, mask: 0, status: 0, oam_addr: 0,
            v: 0, t: 0, fine_x: 0, w: false, read_buf: 0,
            scanline: 0, dot: 0, nmi_requested: false,
        }
    }

    pub fn reset(&mut self) { *self = Self::new(); }

    fn mirror_nt(addr: u16, m: Mirroring) -> usize {
        let a = (addr - 0x2000) & 0x0FFF;
        let tbl = (a / 0x0400) as usize;
        let off = (a & 0x03FF) as usize;
        let bank = match m {
            Mirroring::Horizontal => [0, 0, 1, 1][tbl],
            Mirroring::Vertical => [0, 1, 0, 1][tbl],
            Mirroring::OneScreenLow => 0,
            Mirroring::OneScreenHigh => 1,
        };
        bank * 0x0400 + off
    }

    fn pal_idx(addr: u16) -> usize {
        let i = (addr as usize) & 0x1F;
        match i { 0x10 | 0x14 | 0x18 | 0x1C => i - 0x10, _ => i }
    }

    fn ppu_read(&self, cart: Option<&Cartridge>, addr: u16) -> u8 {
        let a = addr & 0x3FFF;
        match a {
            0x0000..=0x1FFF => cart.map_or(0, |c| c.read_chr(a)),
            0x2000..=0x3EFF => self.vram[Self::mirror_nt(a, cart.map_or(Mirroring::Horizontal, |c| c.mirroring))],
            0x3F00..=0x3FFF => self.palette_ram[Self::pal_idx(a)],
            _ => 0,
        }
    }

    fn ppu_write(&mut self, cart: Option<&mut Cartridge>, addr: u16, val: u8) {
        let a = addr & 0x3FFF;
        match a {
            0x0000..=0x1FFF => if let Some(c) = cart { c.write_chr(a, val); },
            0x2000..=0x3EFF => {
                let m = cart.map_or(Mirroring::Horizontal, |c| c.mirroring);
                self.vram[Self::mirror_nt(a, m)] = val;
            }
            0x3F00..=0x3FFF => self.palette_ram[Self::pal_idx(a)] = val & 0x3F,
            _ => {}
        }
    }

    pub fn cpu_read(&mut self, cart: Option<&Cartridge>, addr: u16) -> u8 {
        match addr & 0x2007 {
            0x2002 => {
                let res = self.status;
                self.status &= !0x80;
                self.w = false;
                res
            }
            0x2004 => self.oam[self.oam_addr as usize],
            0x2007 => {
                let mut data = self.ppu_read(cart, self.v);
                if (self.v & 0x3FFF) >= 0x3F00 {
                    self.read_buf = self.ppu_read(cart, self.v - 0x1000);
                } else {
                    let prev = self.read_buf;
                    self.read_buf = data;
                    data = prev;
                }
                self.v = self.v.wrapping_add(if (self.ctrl & 0x04) != 0 { 32 } else { 1 });
                data
            }
            _ => 0,
        }
    }

    pub fn cpu_write(&mut self, cart: Option<&mut Cartridge>, addr: u16, val: u8) {
        match addr & 0x2007 {
            0x2000 => {
                let prev_nmi = (self.ctrl & 0x80) != 0;
                self.ctrl = val;
                self.t = (self.t & 0xF3FF) | (((val as u16) & 0x03) << 10);
                if !prev_nmi && (val & 0x80) != 0 && (self.status & 0x80) != 0 {
                    self.nmi_requested = true;
                }
            }
            0x2001 => self.mask = val,
            0x2003 => self.oam_addr = val,
            0x2004 => { self.oam[self.oam_addr as usize] = val; self.oam_addr = self.oam_addr.wrapping_add(1); }
            0x2005 => {
                if !self.w {
                    self.fine_x = val & 7;
                    self.t = (self.t & 0xFFE0) | ((val as u16) >> 3);
                } else {
                    self.t = (self.t & 0x8C1F) | (((val as u16) & 7) << 12) | (((val as u16) & 0xF8) << 2);
                }
                self.w = !self.w;
            }
            0x2006 => {
                if !self.w { self.t = (self.t & 0x00FF) | (((val as u16) & 0x3F) << 8); }
                else { self.t = (self.t & 0xFF00) | (val as u16); self.v = self.t; }
                self.w = !self.w;
            }
            0x2007 => {
                self.ppu_write(cart, self.v, val);
                self.v = self.v.wrapping_add(if (self.ctrl & 0x04) != 0 { 32 } else { 1 });
            }
            _ => {}
        }
    }

    pub fn step(&mut self, cart: Option<&Cartridge>, ppu_cycles: u32) -> bool {
        let mut frame_done = false;
        let render_on = (self.mask & 0x18) != 0;
        for _ in 0..ppu_cycles {
            self.dot += 1;
            if self.scanline == 241 && self.dot == 1 {
                self.status |= 0x80;
                if (self.ctrl & 0x80) != 0 { self.nmi_requested = true; }
                frame_done = true;
            } else if self.scanline == 261 && self.dot == 1 {
                self.status &= !0xE0;
            }
            if self.scanline < 240 && self.dot == 256 {
                self.render_scanline(cart, self.scanline as usize);
                if render_on { self.inc_y(); }
            }
            if render_on && (self.scanline < 240 || self.scanline == 261) && self.dot == 257 {
                self.v = (self.v & 0xFBE0) | (self.t & 0x041F);
            }
            if render_on && self.scanline == 261 && self.dot == 280 {
                self.v = (self.v & 0x841F) | (self.t & 0x7BE0);
            }
            if self.dot >= 341 {
                self.dot = 0;
                self.scanline = (self.scanline + 1) % 262;
            }
        }
        frame_done
    }

    fn inc_y(&mut self) {
        if (self.v & 0x7000) != 0x7000 { self.v += 0x1000; }
        else {
            self.v &= !0x7000;
            let mut y = (self.v & 0x03E0) >> 5;
            if y == 29 { y = 0; self.v ^= 0x0800; }
            else if y == 31 { y = 0; }
            else { y += 1; }
            self.v = (self.v & !0x03E0) | (y << 5);
        }
    }

    fn render_scanline(&mut self, cart: Option<&Cartridge>, y: usize) {
        let mut bg_ids = [0u8; SCREEN_WIDTH];
        let mut pal_slots = [0u8; SCREEN_WIDTH];
        let bg_on = (self.mask & 0x08) != 0;
        let spr_on = (self.mask & 0x10) != 0;

        if bg_on {
            let bg_table: u16 = if (self.ctrl & 0x10) != 0 { 0x1000 } else { 0 };
            let mut v = self.v;
            let fine_y = (v >> 12) & 7;
            let mut col = self.fine_x as usize;
            let (mut lo, mut hi, mut attr_hi) = (0u8, 0u8, 0u8);

            for x in 0..SCREEN_WIDTH {
                if x == 0 || col == 0 {
                    let tile = self.ppu_read(cart, 0x2000 | (v & 0x0FFF)) as u16;
                    let attr = self.ppu_read(cart, 0x23C0 | (v & 0x0C00) | ((v >> 4) & 0x38) | ((v >> 2) & 0x07));
                    attr_hi = (attr >> (((v >> 4) & 4) | (v & 2))) & 3;
                    lo = self.ppu_read(cart, bg_table + tile * 16 + fine_y);
                    hi = self.ppu_read(cart, bg_table + tile * 16 + fine_y + 8);
                }
                let bit = 7 - col;
                let cid = if x < 8 && (self.mask & 0x02) == 0 { 0 } else { (((hi >> bit) & 1) << 1) | ((lo >> bit) & 1) };
                bg_ids[x] = cid;
                pal_slots[x] = if cid == 0 { 0 } else { (attr_hi << 2) | cid };
                col += 1;
                if col == 8 {
                    col = 0;
                    if (v & 0x001F) == 31 { v = (v & !0x001F) ^ 0x0400; } else { v += 1; }
                }
            }
        }

        if spr_on {
            let tall = (self.ctrl & 0x20) != 0;
            let h = if tall { 16 } else { 8 };
            let spr_table: u16 = if (self.ctrl & 0x08) != 0 { 0x1000 } else { 0 };
            let mut spr_drawn = [false; SCREEN_WIDTH];
            let mut count = 0;

            for i in 0..64 {
                let sy = (self.oam[i * 4] as usize) + 1;
                if y < sy || y >= sy + h { continue; }
                let tile = self.oam[i * 4 + 1] as u16;
                let attr = self.oam[i * 4 + 2];
                let sx = self.oam[i * 4 + 3] as usize;
                let mut row = y - sy;
                if (attr & 0x80) != 0 { row = h - 1 - row; }
                let (tbl, tid, r) = if tall {
                    let b = (tile & 1) * 0x1000;
                    if row < 8 { (b, tile & 0xFE, row) } else { (b, (tile & 0xFE) + 1, row - 8) }
                } else { (spr_table, tile, row) };
                let lo = self.ppu_read(cart, tbl + tid * 16 + r as u16);
                let hi = self.ppu_read(cart, tbl + tid * 16 + r as u16 + 8);

                for c in 0..8 {
                    let px = sx + c;
                    if px >= SCREEN_WIDTH || (px < 8 && (self.mask & 0x04) == 0) { continue; }
                    let bit = if (attr & 0x40) != 0 { c } else { 7 - c };
                    let cid = (((hi >> bit) & 1) << 1) | ((lo >> bit) & 1);
                    if cid == 0 { continue; }
                    if i == 0 && bg_on && bg_ids[px] != 0 && px < 255 && (px >= 8 || (self.mask & 0x06) == 0x06) {
                        self.status |= 0x40;
                    }
                    if spr_drawn[px] { continue; }
                    spr_drawn[px] = true;
                    if (attr & 0x20) == 0 || bg_ids[px] == 0 {
                        pal_slots[px] = 0x10 | ((attr & 3) << 2) | cid;
                    }
                }
                count += 1;
                if count == 8 { break; }
            }
        }

        for x in 0..SCREEN_WIDTH {
            let rgb = NES_PALETTE[(self.palette_ram[Self::pal_idx(0x3F00 + pal_slots[x] as u16)] & 0x3F) as usize];
            let idx = (y * SCREEN_WIDTH + x) * 4;
            self.frame_buf[idx..idx + 4].copy_from_slice(&[(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255]);
        }
    }
}

impl Default for Ppu { fn default() -> Self { Self::new() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn renders_backdrop_and_triggers_nmi() {
        let mut ppu = Ppu::new();
        ppu.cpu_write(None, 0x2000, 0x80); // Enable NMI
        ppu.palette_ram[0] = 0x22;         // Classic Mario sky blue
        let mut done = false;
        for _ in 0..262 { if ppu.step(None, 341) { done = true; } }
        assert!(done);
        assert!(ppu.nmi_requested);
        assert_eq!(&ppu.frame_buf[0..4], &[0x90, 0x85, 0xFF, 255]);
    }
}

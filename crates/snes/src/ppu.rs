pub const SCREEN_WIDTH: usize = 256;
pub const SCREEN_HEIGHT: usize = 224;

pub struct Ppu {
    pub frame_buf: Vec<u8>,
    pub vram: Vec<u16>,
    pub cgram: [u16; 256],
    pub oam: [u8; 544],
    pub inidisp: u8, pub obsel: u8, pub oam_addr: u16, oam_latch: u8,
    pub bgmode: u8, pub bg_sc: [u8; 4], pub bg_nba: [u8; 2],
    pub bg_hofs: [u16; 4], pub bg_vofs: [u16; 4], bg_prev: u8,
    pub vmain: u8, pub vmaddr: u16, vram_buf: u16,
    cgadd: u8, cg_lsb: u8, cg_latch: bool, pub tm: u8,
    m7: [i16; 6], m7_hofs: i16, m7_vofs: i16, m7_latch: u8, m7_sel: u8,
    pub scanline: u16, pub nmi_flag: bool,
}

impl Ppu {
    pub fn new() -> Self {
        Self {
            frame_buf: vec![0; SCREEN_WIDTH * SCREEN_HEIGHT * 4],
            vram: vec![0; 32768], cgram: [0; 256], oam: [0; 544],
            inidisp: 0x80, obsel: 0, oam_addr: 0, oam_latch: 0,
            bgmode: 0, bg_sc: [0; 4], bg_nba: [0; 2], bg_hofs: [0; 4], bg_vofs: [0; 4], bg_prev: 0,
            vmain: 0, vmaddr: 0, vram_buf: 0, cgadd: 0, cg_lsb: 0, cg_latch: false, tm: 0,
            m7: [0; 6], m7_hofs: 0, m7_vofs: 0, m7_latch: 0, m7_sel: 0,
            scanline: 0, nmi_flag: false,
        }
    }

    pub fn reset(&mut self) { *self = Self::new(); }

    fn rgba(&self, idx: usize) -> [u8; 4] {
        let b = (self.inidisp & 0x0F) as u32;
        if (self.inidisp & 0x80) != 0 || b == 0 { return [0, 0, 0, 255]; }
        let c = self.cgram[idx & 0xFF] as u32;
        let s = b + 1;
        [(((c & 0x1F) * 255 / 31) * s / 16) as u8, ((((c >> 5) & 0x1F) * 255 / 31) * s / 16) as u8, ((((c >> 10) & 0x1F) * 255 / 31) * s / 16) as u8, 255]
    }

    fn vram_step(&self) -> u16 { match self.vmain & 3 { 0 => 1, 1 => 32, _ => 128 } }

    pub fn write(&mut self, addr: u16, v: u8) {
        match addr {
            0x2100 => self.inidisp = v,
            0x2101 => self.obsel = v,
            0x2102 => self.oam_addr = (self.oam_addr & 0xFE00) | ((v as u16) << 1),
            0x2103 => self.oam_addr = (self.oam_addr & 0x01FE) | (((v & 1) as u16) << 9),
            0x2104 => {
                if self.oam_addr < 512 {
                    if (self.oam_addr & 1) == 0 { self.oam_latch = v; }
                    else { let a = (self.oam_addr - 1) as usize; self.oam[a] = self.oam_latch; self.oam[a + 1] = v; }
                } else if (self.oam_addr as usize) < 544 { self.oam[self.oam_addr as usize] = v; }
                self.oam_addr = (self.oam_addr + 1) % 544;
            }
            0x2105 => self.bgmode = v,
            0x2107..=0x210A => self.bg_sc[(addr - 0x2107) as usize] = v,
            0x210B | 0x210C => self.bg_nba[(addr - 0x210B) as usize] = v,
            0x210D..=0x2114 => {
                let idx = ((addr - 0x210D) >> 1) as usize;
                let val = ((v as u16) << 8) | (self.bg_prev as u16);
                self.bg_prev = v;
                if (addr & 1) == 1 { self.bg_hofs[idx] = val; } else { self.bg_vofs[idx] = val; }
                if addr == 0x210D { self.m7_hofs = (((v as i16) << 8) | (self.m7_latch as i16)) << 3 >> 3; self.m7_latch = v; }
                if addr == 0x210E { self.m7_vofs = (((v as i16) << 8) | (self.m7_latch as i16)) << 3 >> 3; self.m7_latch = v; }
            }
            0x2115 => self.vmain = v,
            0x2116 => { self.vmaddr = (self.vmaddr & 0xFF00) | (v as u16); self.vram_buf = self.vram[(self.vmaddr & 0x7FFF) as usize]; }
            0x2117 => { self.vmaddr = (self.vmaddr & 0x00FF) | ((v as u16) << 8); self.vram_buf = self.vram[(self.vmaddr & 0x7FFF) as usize]; }
            0x2118 => { let a = (self.vmaddr & 0x7FFF) as usize; self.vram[a] = (self.vram[a] & 0xFF00) | (v as u16); if (self.vmain & 0x80) == 0 { self.vmaddr = self.vmaddr.wrapping_add(self.vram_step()); } }
            0x2119 => { let a = (self.vmaddr & 0x7FFF) as usize; self.vram[a] = (self.vram[a] & 0x00FF) | ((v as u16) << 8); if (self.vmain & 0x80) != 0 { self.vmaddr = self.vmaddr.wrapping_add(self.vram_step()); } }
            0x211A => self.m7_sel = v,
            0x211B..=0x2120 => { self.m7[(addr - 0x211B) as usize] = ((v as i16) << 8) | (self.m7_latch as i16); self.m7_latch = v; }
            0x2121 => { self.cgadd = v; self.cg_latch = false; }
            0x2122 => {
                if !self.cg_latch { self.cg_lsb = v; }
                else { self.cgram[self.cgadd as usize] = ((v as u16) << 8) | (self.cg_lsb as u16); self.cgadd = self.cgadd.wrapping_add(1); }
                self.cg_latch = !self.cg_latch;
            }
            0x212C => self.tm = v,
            _ => {}
        }
    }

    pub fn read(&mut self, addr: u16) -> u8 {
        match addr {
            0x2134..=0x2136 => { let p = (self.m7[0] as i32) * ((self.m7[1] >> 8) as i8 as i32); (p >> ((addr - 0x2134) * 8)) as u8 }
            0x2138 => { let v = self.oam.get(self.oam_addr as usize).copied().unwrap_or(0); self.oam_addr = (self.oam_addr + 1) % 544; v }
            0x2139 => { let v = self.vram_buf as u8; if (self.vmain & 0x80) == 0 { self.vram_buf = self.vram[(self.vmaddr & 0x7FFF) as usize]; self.vmaddr = self.vmaddr.wrapping_add(self.vram_step()); } v }
            0x213A => { let v = (self.vram_buf >> 8) as u8; if (self.vmain & 0x80) != 0 { self.vram_buf = self.vram[(self.vmaddr & 0x7FFF) as usize]; self.vmaddr = self.vmaddr.wrapping_add(self.vram_step()); } v }
            0x213B => { let c = self.cgram[self.cgadd as usize]; let v = if !self.cg_latch { c as u8 } else { self.cgadd = self.cgadd.wrapping_add(1); (c >> 8) as u8 }; self.cg_latch = !self.cg_latch; v }
            0x213E | 0x213F => 0x01,
            _ => 0,
        }
    }

    fn sample_bg(&self, bg: usize, x: usize, y: usize, bpp: usize) -> Option<(usize, bool)> {
        let sc = self.bg_sc[bg];
        let map_base = ((sc & 0xFC) as usize) << 8;
        let (wt, ht) = (if (sc & 1) != 0 { 64 } else { 32 }, if (sc & 2) != 0 { 64 } else { 32 });
        let (sx, sy) = ((x + self.bg_hofs[bg] as usize) & (wt * 8 - 1), (y + self.bg_vofs[bg] as usize) & (ht * 8 - 1));
        let (tx, ty) = (sx / 8, sy / 8);
        let blk = usize::from(tx >= 32) + if ty >= 32 { if (sc & 1) != 0 { 2 } else { 1 } } else { 0 };
        let entry = self.vram[(map_base + blk * 1024 + (ty & 31) * 32 + (tx & 31)) & 0x7FFF];
        let tile = (entry & 0x03FF) as usize;
        let pal = ((entry >> 10) & 7) as usize;
        let chr_base = (((self.bg_nba[bg >> 1] >> ((bg & 1) * 4)) & 0x0F) as usize) << 12;
        let r = if (entry & 0x8000) != 0 { 7 - (sy & 7) } else { sy & 7 };
        let bit = if (entry & 0x4000) != 0 { sx & 7 } else { 7 - (sx & 7) };
        let mut cid = 0usize;
        for p in 0..(bpp / 2) {
            let w = self.vram[(chr_base + tile * (bpp * 4) + p * 8 + r) & 0x7FFF];
            cid |= ((((w >> bit) & 1) as usize) << (p * 2)) | ((((w >> (8 + bit)) & 1) as usize) << (p * 2 + 1));
        }
        if cid == 0 { return None; }
        let idx = if bpp == 8 { cid } else if (self.bgmode & 7) == 0 { bg * 32 + pal * 4 + cid } else { pal * (1 << bpp) + cid };
        Some((idx, (entry & 0x2000) != 0))
    }

    fn sample_m7(&self, x: usize, y: usize) -> Option<usize> {
        let (a, b, c, d) = (self.m7[0] as i32, self.m7[1] as i32, self.m7[2] as i32, self.m7[3] as i32);
        let (cx, cy) = ((self.m7[4] << 3 >> 3) as i32, (self.m7[5] << 3 >> 3) as i32);
        let (sx, sy) = (x as i32 + self.m7_hofs as i32 - cx, y as i32 + self.m7_vofs as i32 - cy);
        let (px, py) = (((a * sx + b * sy) >> 8) + cx, ((c * sx + d * sy) >> 8) + cy);
        if (self.m7_sel & 0xC0) == 0x80 && !(0..1024).contains(&px) || !(0..1024).contains(&py) {
            if (self.m7_sel & 0xC0) == 0x80 { return None; }
        }
        let tile = (self.vram[(((py & 1023) >> 3) * 128 + ((px & 1023) >> 3)) as usize & 0x3FFF] & 0xFF) as usize;
        let col = (self.vram[(tile * 64 + (py as usize & 7) * 8 + (px as usize & 7)) & 0x7FFF] >> 8) as usize;
        if col == 0 { None } else { Some(col) }
    }

    fn render_sprites(&self, y: usize, spr_col: &mut [u8; 256], spr_prio: &mut [u8; 256]) {
        const SIZES: [(usize, usize); 8] = [(8,16),(8,32),(8,64),(16,32),(16,64),(32,64),(16,32),(16,32)];
        let (small, large) = SIZES[(self.obsel >> 5) as usize];
        let base = ((self.obsel & 7) as usize) << 13;
        let gap = ((((self.obsel >> 3) & 3) as usize) + 1) << 12;
        for i in 0..128 {
            let hi = (self.oam[512 + (i >> 2)] >> ((i & 3) * 2)) & 3;
            let sx = self.oam[i * 4] as i32 - if (hi & 1) != 0 { 256 } else { 0 };
            let sy = self.oam[i * 4 + 1] as usize;
            let sz = if (hi & 2) != 0 { large } else { small };
            let dy = y.wrapping_sub(sy) & 255;
            if dy >= sz { continue; }
            let (tile, attr) = (self.oam[i * 4 + 2] as usize, self.oam[i * 4 + 3]);
            let r = if (attr & 0x80) != 0 { sz - 1 - dy } else { dy };
            let extra = if (attr & 1) != 0 { gap } else { 0 };
            for cx in 0..sz {
                let px = sx + cx as i32;
                if !(0..256).contains(&px) || spr_col[px as usize] != 0 { continue; }
                let c = if (attr & 0x40) != 0 { sz - 1 - cx } else { cx };
                let st = ((tile & 0xF0) + ((r >> 3) << 4) + (((tile & 0x0F) + (c >> 3)) & 0x0F)) & 0xFF;
                let a = (base + extra + st * 16 + (r & 7)) & 0x7FFF;
                let (w0, w1, b) = (self.vram[a], self.vram[(a + 8) & 0x7FFF], 7 - (c & 7));
                let cid = (((w0 >> b) & 1) | (((w0 >> (8 + b)) & 1) << 1) | (((w1 >> b) & 1) << 2) | (((w1 >> (8 + b)) & 1) << 3)) as u8;
                if cid != 0 { spr_col[px as usize] = 128 + ((attr >> 1) & 7) * 16 + cid; spr_prio[px as usize] = (attr >> 4) & 3; }
            }
        }
    }

    fn pick_bg(&self, bg: usize, x: usize, y: usize, bpp: usize) -> Option<(usize, bool)> {
        if (self.tm & (1 << bg)) == 0 { None } else { self.sample_bg(bg, x, y, bpp) }
    }

    pub fn render_scanline(&mut self, y: usize) {
        let mut spr_col = [0u8; SCREEN_WIDTH];
        let mut spr_prio = [0u8; SCREEN_WIDTH];
        if (self.tm & 0x10) != 0 { self.render_sprites(y, &mut spr_col, &mut spr_prio); }
        let mode = self.bgmode & 7;
        for x in 0..SCREEN_WIDTH {
            let bg = match mode {
                0 => self.pick_bg(0,x,y,2).or_else(|| self.pick_bg(1,x,y,2)).or_else(|| self.pick_bg(2,x,y,2)).or_else(|| self.pick_bg(3,x,y,2)),
                1 => self.pick_bg(0,x,y,4).or_else(|| self.pick_bg(1,x,y,4)).or_else(|| self.pick_bg(2,x,y,2)),
                3 => self.pick_bg(0,x,y,8).or_else(|| self.pick_bg(1,x,y,4)),
                7 => if (self.tm & 1) != 0 { self.sample_m7(x, y).map(|c| (c, false)) } else { None },
                _ => self.pick_bg(0,x,y,4).or_else(|| self.pick_bg(1,x,y,4)),
            };
            let (bg_c, bg_p) = bg.unwrap_or((0, false));
            let col = if spr_col[x] != 0 && (bg_c == 0 || spr_prio[x] >= 2 || !bg_p) { spr_col[x] as usize } else { bg_c };
            let px = self.rgba(col);
            let idx = (y * SCREEN_WIDTH + x) * 4;
            self.frame_buf[idx..idx + 4].copy_from_slice(&px);
        }
    }

    pub fn step_scanline(&mut self) -> bool {
        if (self.scanline as usize) < SCREEN_HEIGHT { self.render_scanline(self.scanline as usize); }
        self.scanline += 1;
        if self.scanline == SCREEN_HEIGHT as u16 { self.nmi_flag = true; return true; }
        if self.scanline >= 262 { self.scanline = 0; self.nmi_flag = false; }
        false
    }
}

impl Default for Ppu { fn default() -> Self { Self::new() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn renders_snes_backdrop_and_nmi() {
        let mut p = Ppu::new();
        p.write(0x2100, 0x0F); p.write(0x2121, 0);
        p.write(0x2122, 0xE0); p.write(0x2122, 0x03);
        let mut vblank = false;
        for _ in 0..262 { if p.step_scanline() { vblank = true; } }
        assert!(vblank);
        assert_eq!(&p.frame_buf[0..4], &[0, 255, 0, 255]);
    }
}

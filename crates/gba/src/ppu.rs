pub const SCREEN_WIDTH: usize = 240;
pub const SCREEN_HEIGHT: usize = 160;

pub struct Ppu {
    pub frame_buf: Vec<u8>,
    pub palette: Vec<u8>,
    pub vram: Vec<u8>,
    pub oam: Vec<u8>,
    pub dispcnt: u16,
    pub dispstat: u16,
    pub vcount: u16,
    pub bgcnt: [u16; 4],
    pub bghofs: [u16; 4],
    pub bgvofs: [u16; 4],
    pub bg_pa: [i16; 2], pub bg_pb: [i16; 2], pub bg_pc: [i16; 2], pub bg_pd: [i16; 2],
    pub bg_x: [i32; 2], pub bg_y: [i32; 2],
}

impl Ppu {
    pub fn new() -> Self {
        Self {
            frame_buf: vec![0; SCREEN_WIDTH * SCREEN_HEIGHT * 4],
            palette: vec![0; 0x400], vram: vec![0; 0x18000], oam: vec![0; 0x400],
            dispcnt: 0, dispstat: 0, vcount: 0, bgcnt: [0; 4], bghofs: [0; 4], bgvofs: [0; 4],
            bg_pa: [0x100; 2], bg_pb: [0; 2], bg_pc: [0; 2], bg_pd: [0x100; 2], bg_x: [0; 2], bg_y: [0; 2],
        }
    }

    pub fn reset(&mut self) { *self = Self::new(); }

    fn rgb555(c: u16) -> [u8; 4] {
        [(((c & 0x1F) * 255) / 31) as u8, ((((c >> 5) & 0x1F) * 255) / 31) as u8, ((((c >> 10) & 0x1F) * 255) / 31) as u8, 255]
    }
    fn pal_color(&self, idx: usize) -> [u8; 4] {
        let a = (idx * 2) & 0x3FE;
        Self::rgb555(u16::from_le_bytes([self.palette[a], self.palette[a + 1]]))
    }

    fn sample_bg_text(&self, bg: usize, x: usize, y: usize) -> Option<usize> {
        let cnt = self.bgcnt[bg];
        let sz = (cnt >> 14) & 3;
        let scx = x.wrapping_add(self.bghofs[bg] as usize);
        let scy = y.wrapping_add(self.bgvofs[bg] as usize);
        let (tx, ty) = (scx / 8, scy / 8);
        let (rx, ry) = (scx % 8, scy % 8);
        let map_w = match sz { 1 => 64, 2 => 32, 3 => 64, _ => 32 };
        let map_h = match sz { 2 => 64, 3 => 64, _ => 32 };
        let base_block = (cnt & 0x1F00) as usize * 2;
        let mut blk = (ty / 32) * (map_w / 32) + (tx / 32);
        let local_tx = tx % 32; let local_ty = ty % 32;
        let map_addr = base_block + blk * 2048 + (local_ty * 32 + local_tx) * 2;
        if map_addr + 1 >= self.vram.len() { return None; }
        let entry = u16::from_le_bytes([self.vram[map_addr], self.vram[map_addr + 1]]);
        let tile = (entry & 0x03FF) as usize;
        let hflip = (entry & 0x0400) != 0; let vflip = (entry & 0x0800) != 0;
        let pal = (entry >> 12) as usize;
        let r = if vflip { 7 - ry } else { ry };
        let c = if hflip { 7 - rx } else { rx };
        let chr_base = ((cnt & 0x0003) as usize) * 0x4000;
        let is_256 = (cnt & 0x0080) != 0;
        let cid = if is_256 {
            let addr = chr_base + tile * 64 + r * 8 + c;
            if addr >= self.vram.len() { 0 } else { self.vram[addr] as usize }
        } else {
            let addr = chr_base + tile * 32 + r * 4 + (c / 2);
            if addr >= self.vram.len() { 0 } else { let b = self.vram[addr]; if (c % 2) == 0 { (b & 0x0F) as usize } else { ((b >> 4) & 0x0F) as usize } }
        };
        if cid == 0 { None } else { Some(if is_256 { cid } else { pal * 16 + cid }) }
    }

    fn sample_bg_affine(&self, bg: usize, x: usize, y: usize) -> Option<usize> {
        let cnt = self.bgcnt[bg];
        let map_w = match (cnt >> 14) & 3 { 1 => 64, 2 => 128, 3 => 256, _ => 16 };
        let pa = self.bg_pa[bg - 1] as i32; let pb = self.bg_pb[bg - 1] as i32;
        let pc = self.bg_pc[bg - 1] as i32; let pd = self.bg_pd[bg - 1] as i32;
        let x_f = (x as i32) * pa + (y as i32) * pb + self.bg_x[bg - 1];
        let y_f = (x as i32) * pc + (y as i32) * pd + self.bg_y[bg - 1];
        let (px, py) = (x_f >> 8, y_f >> 8);
        let wrap = (cnt & 0x2000) != 0;
        let (mw, mh) = (map_w * 8, map_w * 8);
        let (fx, fy) = if wrap { (px.rem_euclid(mw), py.rem_euclid(mh)) } else { (px, py) };
        if !(0..mw).contains(&fx) || !(0..mh).contains(&fy) { return None; }
        let (tx, ty) = (fx as usize / 8, fy as usize / 8);
        let (rx, ry) = (fx as usize % 8, fy as usize % 8);
        let base = ((cnt & 0x1F00) as usize) * 2;
        let map_addr = base + ty * map_w as usize + tx;
        if map_addr >= self.vram.len() { return None; }
        let tile = self.vram[map_addr] as usize;
        let chr_base = ((cnt & 0x0003) as usize) * 0x4000;
        let addr = chr_base + tile * 64 + ry * 8 + rx;
        if addr >= self.vram.len() { return None; }
        let cid = self.vram[addr] as usize;
        if cid == 0 { None } else { Some(cid) }
    }

    fn sample_bitmap(&self, x: usize, y: usize) -> [u8; 4] {
        let mode = self.dispcnt & 7;
        if mode == 3 {
            let addr = (y * SCREEN_WIDTH + x) * 2;
            if addr + 1 < self.vram.len() { Self::rgb555(u16::from_le_bytes([self.vram[addr], self.vram[addr + 1]])) } else { [0,0,0,255] }
        } else if mode == 4 {
            let addr = y * SCREEN_WIDTH + x;
            if addr < self.vram.len() { let idx = self.vram[addr] as usize; self.pal_color(idx) } else { [0,0,0,255] }
        } else if mode == 5 {
            if x < 160 && y < 128 {
                let addr = (y * 160 + x) * 2;
                if addr + 1 < self.vram.len() { Self::rgb555(u16::from_le_bytes([self.vram[addr], self.vram[addr + 1]])) } else { [0,0,0,255] }
            } else { [0,0,0,255] }
        } else { [0,0,0,255] }
    }

    fn render_sprites(&self, y: usize, spr_col: &mut [usize; SCREEN_WIDTH]) {
        for i in (0..128).rev() {
            let oam_off = i * 8;
            let a0 = u16::from_le_bytes([self.oam[oam_off], self.oam[oam_off + 1]]);
            if (a0 & 0x0200) != 0 { continue; } // disabled
            let a1 = u16::from_le_bytes([self.oam[oam_off + 2], self.oam[oam_off + 3]]);
            let a2 = u16::from_le_bytes([self.oam[oam_off + 4], self.oam[oam_off + 5]]);
            let sy = (a0 & 0xFF) as usize;
            let sx = (a1 & 0x01FF) as i32;
            let shape = (a0 >> 14) & 3; let size = (a1 >> 14) & 3;
            let (w, h) = match (shape, size) {
                (0,0)=>(8,8),(0,1)=>(16,16),(0,2)=>(32,32),(0,3)=>(64,64),
                (1,0)=>(16,8),(1,1)=>(32,8),(1,2)=>(32,16),(1,3)=>(64,32),
                (2,0)=>(8,16),(2,1)=>(8,32),(2,2)=>(16,32),(2,3)=>(32,64),
                _ => (8,8)
            };
            let dy = (y.wrapping_sub(sy)) & 255;
            if dy >= h { continue; }
            let hflip = (a1 & 0x1000) != 0; let vflip = (a1 & 0x2000) != 0;
            let r = if vflip { h - 1 - dy } else { dy };
            let tile = (a2 & 0x03FF) as usize;
            let pal = ((a2 >> 12) & 0x0F) as usize;
            let is_256 = (a0 & 0x2000) != 0;
            let chr_base = 0x10000;
            for cx in 0..w {
                let px = sx + cx as i32;
                if !(0..SCREEN_WIDTH as i32).contains(&px) { continue; }
                let c = if hflip { w - 1 - cx } else { cx };
                let t_off = tile + (r / 8) * 32 + (c / 8);
                let (tr, tc) = (r % 8, c % 8);
                let cid = if is_256 {
                    let addr = chr_base + t_off * 64 + tr * 8 + tc;
                    if addr < self.vram.len() { self.vram[addr] as usize } else { 0 }
                } else {
                    let addr = chr_base + t_off * 32 + tr * 4 + (tc / 2);
                    if addr < self.vram.len() {
                        let b = self.vram[addr]; if (tc % 2) == 0 { (b & 0x0F) as usize } else { ((b >> 4) & 0x0F) as usize }
                    } else { 0 }
                };
                if cid != 0 { spr_col[px as usize] = 256 + (if is_256 { cid } else { pal * 16 + cid }); }
            }
        }
    }

    pub fn render_scanline(&mut self, y: usize) {
        let mut spr_col = [0usize; SCREEN_WIDTH];
        if (self.dispcnt & 0x1000) != 0 { self.render_sprites(y, &mut spr_col); }
        let mode = self.dispcnt & 7;
        for x in 0..SCREEN_WIDTH {
            let px = if spr_col[x] != 0 {
                self.pal_color(spr_col[x])
            } else if mode >= 3 {
                self.sample_bitmap(x, y)
            } else {
                let mut cid = None;
                for bg in 0..4 {
                    if (self.dispcnt & (1 << (8 + bg))) == 0 { continue; }
                    let c = if mode == 0 || (mode == 1 && bg <= 1) { self.sample_bg_text(bg, x, y) }
                            else if (mode == 1 && bg == 2) || (mode == 2 && bg >= 2) { self.sample_bg_affine(bg, x, y) }
                            else { None };
                    if c.is_some() { cid = c; break; }
                }
                self.pal_color(cid.unwrap_or(0))
            };
            let idx = (y * SCREEN_WIDTH + x) * 4;
            self.frame_buf[idx..idx + 4].copy_from_slice(&px);
        }
    }

    pub fn step_scanline(&mut self) -> (bool, bool) {
        if (self.vcount as usize) < SCREEN_HEIGHT { self.render_scanline(self.vcount as usize); }
        self.vcount += 1;
        let mut vblank_irq = false;
        if self.vcount == SCREEN_HEIGHT as u16 {
            self.dispstat |= 0x0001; // in VBlank
            if (self.dispstat & 0x0008) != 0 { vblank_irq = true; }
        }
        if self.vcount >= 228 {
            self.vcount = 0;
            self.dispstat &= !0x0001;
        }
        (self.vcount == SCREEN_HEIGHT as u16, vblank_irq)
    }
}

impl Default for Ppu { fn default() -> Self { Self::new() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn renders_mode3_bitmap_pixel() {
        let mut ppu = Ppu::new();
        ppu.dispcnt = 3; // Mode 3 (240x160 15-bit color)
        // Red pixel at (0, 0)
        ppu.vram[0] = 0x1F; ppu.vram[1] = 0x00;
        ppu.render_scanline(0);
        assert_eq!(&ppu.frame_buf[0..4], &[255, 0, 0, 255]);
    }
}

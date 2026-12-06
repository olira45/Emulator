use crate::bus::Bus;

pub const FLAG_N: u32 = 1 << 31;
pub const FLAG_Z: u32 = 1 << 30;
pub const FLAG_C: u32 = 1 << 29;
pub const FLAG_V: u32 = 1 << 28;
pub const FLAG_I: u32 = 1 << 7;
pub const FLAG_T: u32 = 1 << 5;

pub struct Cpu {
    pub r: [u32; 16],
    pub cpsr: u32,
    pub halted: bool,
}

impl Cpu {
    pub fn new() -> Self {
        let mut c = Self { r: [0; 16], cpsr: 0x1F, halted: false };
        c.r[13] = 0x03007F00;
        c.r[15] = 0x08000000;
        c
    }

    pub fn reset(&mut self) { *self = Self::new(); }
    pub fn thumb(&self) -> bool { (self.cpsr & FLAG_T) != 0 }
    pub fn flag(&self, m: u32) -> bool { (self.cpsr & m) != 0 }
    pub fn set_flag(&mut self, m: u32, on: bool) {
        if on { self.cpsr |= m; } else { self.cpsr &= !m; }
    }
    pub fn set_zn(&mut self, val: u32) -> u32 {
        self.set_flag(FLAG_Z, val == 0);
        self.set_flag(FLAG_N, (val & 0x80000000) != 0);
        val
    }

    pub fn fetch16(&mut self, bus: &Bus) -> u16 {
        let p = self.r[15];
        self.r[15] = p.wrapping_add(2);
        bus.read16(p)
    }

    pub fn fetch32(&mut self, bus: &Bus) -> u32 {
        let p = self.r[15];
        self.r[15] = p.wrapping_add(4);
        bus.read32(p)
    }

    pub fn handle_swi(&mut self, comment: u8, bus: &mut Bus) {
        match comment {
            0x00 => self.reset(),
            0x04 | 0x05 => self.halted = true,
            0x06 => {
                let (n, d) = (self.r[0] as i32, self.r[1] as i32);
                if d != 0 {
                    self.r[0] = (n / d) as u32;
                    self.r[1] = (n % d) as u32;
                    self.r[3] = (n / d).abs() as u32;
                }
            }
            0x0B => {
                let (mut s, mut d, cnt) = (self.r[0], self.r[1], self.r[2]);
                let len = (cnt & 0x1FFFFF) as usize;
                let is_fill = (cnt & (1 << 24)) != 0;
                let is_32 = (cnt & (1 << 26)) != 0;
                if is_32 {
                    let fill_val = if is_fill { bus.read32(s) } else { 0 };
                    for _ in 0..len {
                        let v = if is_fill { fill_val } else { let v = bus.read32(s); s += 4; v };
                        bus.write32(d, v);
                        d += 4;
                    }
                } else {
                    let fill_val = if is_fill { bus.read16(s) } else { 0 };
                    for _ in 0..len {
                        let v = if is_fill { fill_val } else { let v = bus.read16(s); s += 2; v };
                        bus.write16(d, v);
                        d += 2;
                    }
                }
            }
            _ => {}
        }
    }

    fn add_flags(&mut self, a: u32, b: u32, c: u32) -> u32 {
        let (r1, o1) = a.overflowing_add(b);
        let (r2, o2) = r1.overflowing_add(c);
        self.set_flag(FLAG_C, o1 || o2);
        self.set_flag(FLAG_V, (!(a ^ b) & (a ^ r2) & 0x80000000) != 0);
        self.set_zn(r2)
    }

    fn sub_flags(&mut self, a: u32, b: u32, c: u32) -> u32 {
        self.add_flags(a, !b, if c == 0 { 1 } else { 0 })
    }

    pub fn step_thumb(&mut self, bus: &mut Bus) -> u32 {
        let op = self.fetch16(bus) as u32;
        match op >> 11 {
            0..=2 => {
                let (shift, rd, v) = ((op >> 6) & 0x1F, (op & 7) as usize, self.r[((op >> 3) & 7) as usize]);
                let res = match (op >> 11) & 3 {
                    0 => if shift > 0 { self.set_flag(FLAG_C, (v & (1 << (32 - shift))) != 0); v << shift } else { v },
                    1 => if shift > 0 { self.set_flag(FLAG_C, (v & (1 << (shift - 1))) != 0); v >> shift } else { self.set_flag(FLAG_C, (v & 0x80000000) != 0); 0 },
                    _ => {
                        let s = v as i32;
                        if shift > 0 { self.set_flag(FLAG_C, (s & (1 << (shift - 1))) != 0); (s >> shift) as u32 }
                        else { self.set_flag(FLAG_C, s < 0); if s < 0 { 0xFFFFFFFF } else { 0 } }
                    }
                };
                self.r[rd] = self.set_zn(res);
            }
            3 => {
                let rd = (op & 7) as usize;
                let (rn, rs) = (if (op & 0x0400) != 0 { (op >> 6) & 7 } else { self.r[((op >> 6) & 7) as usize] }, self.r[((op >> 3) & 7) as usize]);
                self.r[rd] = if (op & 0x0200) != 0 { self.sub_flags(rs, rn, 0) } else { self.add_flags(rs, rn, 0) };
            }
            4..=7 => {
                let (rd, imm) = (((op >> 8) & 7) as usize, op & 0xFF);
                match (op >> 11) & 3 {
                    0 => self.r[rd] = self.set_zn(imm),
                    1 => { let _ = self.sub_flags(self.r[rd], imm, 0); }
                    2 => { let c = self.r[rd]; self.r[rd] = self.add_flags(c, imm, 0); }
                    _ => { let c = self.r[rd]; self.r[rd] = self.sub_flags(c, imm, 0); }
                }
            }
            8..=11 => {
                if (op >> 11) == 9 {
                    self.r[(op & 7) as usize] = bus.read32((self.r[15] & !2).wrapping_add((op & 0xFF) * 4));
                } else if (op >> 10) == 17 {
                    let (mut rd, mut rs) = ((op & 7) as usize, ((op >> 3) & 7) as usize);
                    if (op & 0x80) != 0 { rd += 8; }
                    if (op & 0x40) != 0 { rs += 8; }
                    match (op >> 8) & 3 {
                        0 => self.r[rd] = self.r[rd].wrapping_add(self.r[rs]),
                        1 => { let _ = self.sub_flags(self.r[rd], self.r[rs], 0); }
                        2 => self.r[rd] = self.r[rs],
                        3 => { self.set_flag(FLAG_T, (self.r[rs] & 1) != 0); self.r[15] = self.r[rs] & !1; }
                        _ => {}
                    }
                }
            }
            22..=23 => if (op >> 8) == 0xDF { self.handle_swi((op & 0xFF) as u8, bus); }
            26..=27 => {
                let cond = (op >> 8) & 0x0F;
                let pass = match cond { 0 => self.flag(FLAG_Z), 1 => !self.flag(FLAG_Z), 14 => true, _ => false };
                if pass { self.r[15] = self.r[15].wrapping_add((((op & 0xFF) << 24) as i32 >> 23) as u32).wrapping_add(2); }
            }
            28 => self.r[15] = self.r[15].wrapping_add((((op & 0x7FF) << 21) as i32 >> 20) as u32).wrapping_add(2),
            30..=31 => {
                let off = op & 0x7FF;
                if (op & 0x800) == 0 {
                    self.r[14] = self.r[15].wrapping_add((((off << 21) as i32) >> 9) as u32).wrapping_add(2);
                } else {
                    let n = self.r[14].wrapping_add(off << 1);
                    self.r[14] = self.r[15] | 1;
                    self.r[15] = n;
                }
            }
            _ => {}
        }
        2
    }

    pub fn step_arm(&mut self, bus: &mut Bus) -> u32 {
        let op = self.fetch32(bus);
        let cond = op >> 28;
        let pass = match cond { 0 => self.flag(FLAG_Z), 1 => !self.flag(FLAG_Z), 14 => true, _ => false };
        if !pass { return 4; }

        if (op & 0x0F000000) == 0x0F000000 {
            self.handle_swi(((op >> 16) & 0xFF) as u8, bus);
        } else if (op & 0x0FFFFFD0) == 0x012FFF10 {
            let rm = (op & 0x0F) as usize;
            let v = self.r[rm];
            self.set_flag(FLAG_T, (v & 1) != 0);
            if (op & 0x20) != 0 { self.r[14] = self.r[15]; }
            self.r[15] = v & !1;
        } else if (op & 0x0E000000) == 0x0A000000 {
            let off = (((op & 0x00FFFFFF) << 8) as i32) >> 6;
            if (op & 0x01000000) != 0 { self.r[14] = self.r[15]; }
            self.r[15] = self.r[15].wrapping_add(off as u32).wrapping_add(4);
        } else if (op & 0x0C000000) == 0x04000000 {
            let rd = ((op >> 12) & 0x0F) as usize;
            let rn = ((op >> 16) & 0x0F) as usize;
            let imm = op & 0xFFF;
            let is_up = (op & 0x00800000) != 0;
            let addr = if is_up { self.r[rn].wrapping_add(imm) } else { self.r[rn].wrapping_sub(imm) };
            if (op & 0x00100000) != 0 { self.r[rd] = bus.read32(addr); } else { bus.write32(addr, self.r[rd]); }
        }
        4
    }

    pub fn step(&mut self, bus: &mut Bus) -> u32 {
        if self.halted { 4 } else if self.thumb() { self.step_thumb(bus) } else { self.step_arm(bus) }
    }
}

impl Default for Cpu { fn default() -> Self { Self::new() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gba_arm_branch_and_bx_to_thumb() {
        let mut bus = Bus::new();
        let mut cpu = Cpu::new();
        cpu.cpsr = 0x1F;
        cpu.r[15] = 0x03000000;
        bus.write32(0x03000000, 0xEA000000);
        bus.write32(0x03000008, 0xE12FFF10);
        cpu.r[0] = 0x03000021;
        cpu.step(&mut bus);
        assert_eq!(cpu.r[15], 0x03000008);
        cpu.step(&mut bus);
        assert!(cpu.thumb());
        assert_eq!(cpu.r[15], 0x03000020);
    }
}

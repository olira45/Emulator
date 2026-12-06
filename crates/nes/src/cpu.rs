use crate::bus::Bus;

pub const FLAG_C: u8 = 0x01;
pub const FLAG_Z: u8 = 0x02;
pub const FLAG_I: u8 = 0x04;
pub const FLAG_D: u8 = 0x08;
pub const FLAG_B: u8 = 0x10;
pub const FLAG_U: u8 = 0x20;
pub const FLAG_V: u8 = 0x40;
pub const FLAG_N: u8 = 0x80;

pub struct Cpu { pub a: u8, pub x: u8, pub y: u8, pub sp: u8, pub p: u8, pub pc: u16 }

impl Cpu {
    pub fn new() -> Self { Self { a: 0, x: 0, y: 0, sp: 0xFD, p: 0x24, pc: 0x8000 } }
    pub fn reset(&mut self, bus: &mut Bus) { *self = Self::new(); self.pc = bus.read16(0xFFFC); }
    pub fn flag(&self, m: u8) -> bool { (self.p & m) != 0 }
    pub fn set_flag(&mut self, m: u8, on: bool) { if on { self.p |= m; } else { self.p &= !m; } }
    fn set_zn(&mut self, v: u8) -> u8 { self.set_flag(FLAG_Z, v == 0); self.set_flag(FLAG_N, (v & 0x80) != 0); v }
    fn fetch8(&mut self, bus: &mut Bus) -> u8 { let v = bus.read(self.pc); self.pc = self.pc.wrapping_add(1); v }
    fn fetch16(&mut self, bus: &mut Bus) -> u16 { (self.fetch8(bus) as u16) | ((self.fetch8(bus) as u16) << 8) }
    fn push(&mut self, bus: &mut Bus, v: u8) { bus.write(0x0100 | self.sp as u16, v); self.sp = self.sp.wrapping_sub(1); }
    fn pop(&mut self, bus: &mut Bus) -> u8 { self.sp = self.sp.wrapping_add(1); bus.read(0x0100 | self.sp as u16) }
    fn push16(&mut self, bus: &mut Bus, v: u16) { self.push(bus, (v >> 8) as u8); self.push(bus, v as u8); }
    fn pop16(&mut self, bus: &mut Bus) -> u16 { (self.pop(bus) as u16) | ((self.pop(bus) as u16) << 8) }

    pub fn nmi(&mut self, bus: &mut Bus) -> u32 {
        self.push16(bus, self.pc); self.push(bus, (self.p & !FLAG_B) | FLAG_U);
        self.set_flag(FLAG_I, true); self.pc = bus.read16(0xFFFA); 7
    }
    pub fn irq(&mut self, bus: &mut Bus) -> u32 {
        if self.flag(FLAG_I) { return 0; }
        self.push16(bus, self.pc); self.push(bus, (self.p & !FLAG_B) | FLAG_U);
        self.set_flag(FLAG_I, true); self.pc = bus.read16(0xFFFE); 7
    }

    fn adc(&mut self, v: u8) {
        let sum = (self.a as u16) + (v as u16) + u16::from(self.flag(FLAG_C));
        let res = sum as u8;
        self.set_flag(FLAG_C, sum > 0xFF);
        self.set_flag(FLAG_V, (!(self.a ^ v) & (self.a ^ res) & 0x80) != 0);
        self.a = self.set_zn(res);
    }
    fn sbc(&mut self, v: u8) { self.adc(!v); }
    fn and_op(&mut self, v: u8) { self.a = self.set_zn(self.a & v); }
    fn ora_op(&mut self, v: u8) { self.a = self.set_zn(self.a | v); }
    fn eor_op(&mut self, v: u8) { self.a = self.set_zn(self.a ^ v); }
    fn cmp_a(&mut self, v: u8) { self.cmp(self.a, v); }
    fn cmp(&mut self, r: u8, v: u8) { self.set_flag(FLAG_C, r >= v); self.set_zn(r.wrapping_sub(v)); }
    fn branch(&mut self, bus: &mut Bus, cond: bool) -> u32 {
        let off = self.fetch8(bus) as i8 as i16;
        if !cond { return 2; }
        let next = self.pc.wrapping_add_signed(off);
        let extra = if (next & 0xFF00) != (self.pc & 0xFF00) { 2 } else { 1 };
        self.pc = next; 2 + extra
    }
    fn inc_m(&mut self, v: u8) -> u8 { self.set_zn(v.wrapping_add(1)) }
    fn dec_m(&mut self, v: u8) -> u8 { self.set_zn(v.wrapping_sub(1)) }
    fn asl(&mut self, v: u8) -> u8 { self.set_flag(FLAG_C, (v & 0x80) != 0); self.set_zn(v << 1) }
    fn lsr(&mut self, v: u8) -> u8 { self.set_flag(FLAG_C, (v & 1) != 0); self.set_zn(v >> 1) }
    fn rol(&mut self, v: u8) -> u8 { let c = u8::from(self.flag(FLAG_C)); self.set_flag(FLAG_C, (v & 0x80) != 0); self.set_zn((v << 1) | c) }
    fn ror(&mut self, v: u8) -> u8 { let c = u8::from(self.flag(FLAG_C)) << 7; self.set_flag(FLAG_C, (v & 1) != 0); self.set_zn((v >> 1) | c) }
}

#[derive(Clone, Copy)]
enum Mode { Imm, Zp, Zpx, Zpy, Abs, Abx, Aby, Izx, Izy }

impl Cpu {
    fn addr(&mut self, bus: &mut Bus, m: Mode) -> (u16, bool) {
        match m {
            Mode::Imm => { let a = self.pc; self.pc = self.pc.wrapping_add(1); (a, false) }
            Mode::Zp => (self.fetch8(bus) as u16, false),
            Mode::Zpx => (self.fetch8(bus).wrapping_add(self.x) as u16, false),
            Mode::Zpy => (self.fetch8(bus).wrapping_add(self.y) as u16, false),
            Mode::Abs => (self.fetch16(bus), false),
            Mode::Abx => { let b = self.fetch16(bus); let a = b.wrapping_add(self.x as u16); (a, (b & 0xFF00) != (a & 0xFF00)) }
            Mode::Aby => { let b = self.fetch16(bus); let a = b.wrapping_add(self.y as u16); (a, (b & 0xFF00) != (a & 0xFF00)) }
            Mode::Izx => { let z = self.fetch8(bus).wrapping_add(self.x); ((bus.read(z as u16) as u16) | ((bus.read(z.wrapping_add(1) as u16) as u16) << 8), false) }
            Mode::Izy => { let z = self.fetch8(bus); let b = (bus.read(z as u16) as u16) | ((bus.read(z.wrapping_add(1) as u16) as u16) << 8); let a = b.wrapping_add(self.y as u16); (a, (b & 0xFF00) != (a & 0xFF00)) }
        }
    }


    fn ld(&mut self, bus: &mut Bus, m: Mode, cyc: u32, pg: bool) -> (u8, u32) {
        let (a, c) = self.addr(bus, m); let v = bus.read(a); (self.set_zn(v), cyc + u32::from(pg && c))
    }
    fn st(&mut self, bus: &mut Bus, m: Mode, cyc: u32, v: u8) -> u32 { let (a, _) = self.addr(bus, m); bus.write(a, v); cyc }
    fn alu(&mut self, bus: &mut Bus, m: Mode, cyc: u32, pg: bool, f: fn(&mut Self, u8)) -> u32 {
        let (a, c) = self.addr(bus, m); let v = bus.read(a); f(self, v); cyc + u32::from(pg && c)
    }
    fn rmw(&mut self, bus: &mut Bus, m: Mode, cyc: u32, f: fn(&mut Self, u8) -> u8) -> u32 {
        let (a, _) = self.addr(bus, m); let v = f(self, bus.read(a)); bus.write(a, v); cyc
    }
    pub fn step(&mut self, bus: &mut Bus) -> u32 {
        let op = self.fetch8(bus);
        match op {
            0xA9 => { let (v, c) = self.ld(bus, Mode::Imm, 2, false); self.a = v; c }
            0xA5 => { let (v, c) = self.ld(bus, Mode::Zp, 3, false); self.a = v; c }
            0xB5 => { let (v, c) = self.ld(bus, Mode::Zpx, 4, false); self.a = v; c }
            0xAD => { let (v, c) = self.ld(bus, Mode::Abs, 4, false); self.a = v; c }
            0xBD => { let (v, c) = self.ld(bus, Mode::Abx, 4, true); self.a = v; c }
            0xB9 => { let (v, c) = self.ld(bus, Mode::Aby, 4, true); self.a = v; c }
            0xA1 => { let (v, c) = self.ld(bus, Mode::Izx, 6, false); self.a = v; c }
            0xB1 => { let (v, c) = self.ld(bus, Mode::Izy, 5, true); self.a = v; c }
            0xA2 => { let (v, c) = self.ld(bus, Mode::Imm, 2, false); self.x = v; c }
            0xA6 => { let (v, c) = self.ld(bus, Mode::Zp, 3, false); self.x = v; c }
            0xB6 => { let (v, c) = self.ld(bus, Mode::Zpy, 4, false); self.x = v; c }
            0xAE => { let (v, c) = self.ld(bus, Mode::Abs, 4, false); self.x = v; c }
            0xBE => { let (v, c) = self.ld(bus, Mode::Aby, 4, true); self.x = v; c }
            0xA0 => { let (v, c) = self.ld(bus, Mode::Imm, 2, false); self.y = v; c }
            0xA4 => { let (v, c) = self.ld(bus, Mode::Zp, 3, false); self.y = v; c }
            0xB4 => { let (v, c) = self.ld(bus, Mode::Zpx, 4, false); self.y = v; c }
            0xAC => { let (v, c) = self.ld(bus, Mode::Abs, 4, false); self.y = v; c }
            0xBC => { let (v, c) = self.ld(bus, Mode::Abx, 4, true); self.y = v; c }
            0x85 => self.st(bus, Mode::Zp, 3, self.a),
            0x95 => self.st(bus, Mode::Zpx, 4, self.a),
            0x8D => self.st(bus, Mode::Abs, 4, self.a),
            0x9D => self.st(bus, Mode::Abx, 5, self.a),
            0x99 => self.st(bus, Mode::Aby, 5, self.a),
            0x81 => self.st(bus, Mode::Izx, 6, self.a),
            0x91 => self.st(bus, Mode::Izy, 6, self.a),
            0x86 => self.st(bus, Mode::Zp, 3, self.x),
            0x96 => self.st(bus, Mode::Zpy, 4, self.x),
            0x8E => self.st(bus, Mode::Abs, 4, self.x),
            0x84 => self.st(bus, Mode::Zp, 3, self.y),
            0x94 => self.st(bus, Mode::Zpx, 4, self.y),
            0x8C => self.st(bus, Mode::Abs, 4, self.y),
            0x69 => self.alu(bus, Mode::Imm, 2, false, Self::adc),
            0x65 => self.alu(bus, Mode::Zp, 3, false, Self::adc),
            0x75 => self.alu(bus, Mode::Zpx, 4, false, Self::adc),
            0x6D => self.alu(bus, Mode::Abs, 4, false, Self::adc),
            0x7D => self.alu(bus, Mode::Abx, 4, true, Self::adc),
            0x79 => self.alu(bus, Mode::Aby, 4, true, Self::adc),
            0x61 => self.alu(bus, Mode::Izx, 6, false, Self::adc),
            0x71 => self.alu(bus, Mode::Izy, 5, true, Self::adc),
            0xE9 => self.alu(bus, Mode::Imm, 2, false, Self::sbc),
            0xE5 => self.alu(bus, Mode::Zp, 3, false, Self::sbc),
            0xF5 => self.alu(bus, Mode::Zpx, 4, false, Self::sbc),
            0xED => self.alu(bus, Mode::Abs, 4, false, Self::sbc),
            0xFD => self.alu(bus, Mode::Abx, 4, true, Self::sbc),
            0xF9 => self.alu(bus, Mode::Aby, 4, true, Self::sbc),
            0xE1 => self.alu(bus, Mode::Izx, 6, false, Self::sbc),
            0xF1 => self.alu(bus, Mode::Izy, 5, true, Self::sbc),
            0x29 => self.alu(bus, Mode::Imm, 2, false, Self::and_op),
            0x25 => self.alu(bus, Mode::Zp, 3, false, Self::and_op),
            0x35 => self.alu(bus, Mode::Zpx, 4, false, Self::and_op),
            0x2D => self.alu(bus, Mode::Abs, 4, false, Self::and_op),
            0x3D => self.alu(bus, Mode::Abx, 4, true, Self::and_op),
            0x39 => self.alu(bus, Mode::Aby, 4, true, Self::and_op),
            0x21 => self.alu(bus, Mode::Izx, 6, false, Self::and_op),
            0x31 => self.alu(bus, Mode::Izy, 5, true, Self::and_op),
            0x09 => self.alu(bus, Mode::Imm, 2, false, Self::ora_op),
            0x05 => self.alu(bus, Mode::Zp, 3, false, Self::ora_op),
            0x15 => self.alu(bus, Mode::Zpx, 4, false, Self::ora_op),
            0x0D => self.alu(bus, Mode::Abs, 4, false, Self::ora_op),
            0x1D => self.alu(bus, Mode::Abx, 4, true, Self::ora_op),
            0x19 => self.alu(bus, Mode::Aby, 4, true, Self::ora_op),
            0x01 => self.alu(bus, Mode::Izx, 6, false, Self::ora_op),
            0x11 => self.alu(bus, Mode::Izy, 5, true, Self::ora_op),
            0x49 => self.alu(bus, Mode::Imm, 2, false, Self::eor_op),
            0x45 => self.alu(bus, Mode::Zp, 3, false, Self::eor_op),
            0x55 => self.alu(bus, Mode::Zpx, 4, false, Self::eor_op),
            0x4D => self.alu(bus, Mode::Abs, 4, false, Self::eor_op),
            0x5D => self.alu(bus, Mode::Abx, 4, true, Self::eor_op),
            0x59 => self.alu(bus, Mode::Aby, 4, true, Self::eor_op),
            0x41 => self.alu(bus, Mode::Izx, 6, false, Self::eor_op),
            0x51 => self.alu(bus, Mode::Izy, 5, true, Self::eor_op),
            0xC9 => self.alu(bus, Mode::Imm, 2, false, Self::cmp_a),
            0xC5 => self.alu(bus, Mode::Zp, 3, false, Self::cmp_a),
            0xD5 => self.alu(bus, Mode::Zpx, 4, false, Self::cmp_a),
            0xCD => self.alu(bus, Mode::Abs, 4, false, Self::cmp_a),
            0xDD => self.alu(bus, Mode::Abx, 4, true, Self::cmp_a),
            0xD9 => self.alu(bus, Mode::Aby, 4, true, Self::cmp_a),
            0xC1 => self.alu(bus, Mode::Izx, 6, false, Self::cmp_a),
            0xD1 => self.alu(bus, Mode::Izy, 5, true, Self::cmp_a),
            0xE6 => self.rmw(bus, Mode::Zp, 5, Self::inc_m),
            0xF6 => self.rmw(bus, Mode::Zpx, 6, Self::inc_m),
            0xEE => self.rmw(bus, Mode::Abs, 6, Self::inc_m),
            0xFE => self.rmw(bus, Mode::Abx, 7, Self::inc_m),
            0xC6 => self.rmw(bus, Mode::Zp, 5, Self::dec_m),
            0xD6 => self.rmw(bus, Mode::Zpx, 6, Self::dec_m),
            0xCE => self.rmw(bus, Mode::Abs, 6, Self::dec_m),
            0xDE => self.rmw(bus, Mode::Abx, 7, Self::dec_m),
            0x06 => self.rmw(bus, Mode::Zp, 5, Self::asl),
            0x16 => self.rmw(bus, Mode::Zpx, 6, Self::asl),
            0x0E => self.rmw(bus, Mode::Abs, 6, Self::asl),
            0x1E => self.rmw(bus, Mode::Abx, 7, Self::asl),
            0x46 => self.rmw(bus, Mode::Zp, 5, Self::lsr),
            0x56 => self.rmw(bus, Mode::Zpx, 6, Self::lsr),
            0x4E => self.rmw(bus, Mode::Abs, 6, Self::lsr),
            0x5E => self.rmw(bus, Mode::Abx, 7, Self::lsr),
            0x26 => self.rmw(bus, Mode::Zp, 5, Self::rol),
            0x36 => self.rmw(bus, Mode::Zpx, 6, Self::rol),
            0x2E => self.rmw(bus, Mode::Abs, 6, Self::rol),
            0x3E => self.rmw(bus, Mode::Abx, 7, Self::rol),
            0x66 => self.rmw(bus, Mode::Zp, 5, Self::ror),
            0x76 => self.rmw(bus, Mode::Zpx, 6, Self::ror),
            0x6E => self.rmw(bus, Mode::Abs, 6, Self::ror),
            0x7E => self.rmw(bus, Mode::Abx, 7, Self::ror),
            0x00 => { self.pc = self.pc.wrapping_add(1); self.push16(bus, self.pc); self.push(bus, self.p | FLAG_B | FLAG_U); self.set_flag(FLAG_I, true); self.pc = bus.read16(0xFFFE); 7 }
            0xEA => 2,
            0x18 => { self.set_flag(FLAG_C, false); 2 } 0x38 => { self.set_flag(FLAG_C, true); 2 }
            0x58 => { self.set_flag(FLAG_I, false); 2 } 0x78 => { self.set_flag(FLAG_I, true); 2 }
            0xB8 => { self.set_flag(FLAG_V, false); 2 } 0xD8 => { self.set_flag(FLAG_D, false); 2 }
            0xF8 => { self.set_flag(FLAG_D, true); 2 }
            0xAA => { self.x = self.set_zn(self.a); 2 } 0x8A => { self.a = self.set_zn(self.x); 2 }
            0xA8 => { self.y = self.set_zn(self.a); 2 } 0x98 => { self.a = self.set_zn(self.y); 2 }
            0xBA => { self.x = self.set_zn(self.sp); 2 } 0x9A => { self.sp = self.x; 2 }
            0x48 => { self.push(bus, self.a); 3 } 0x68 => { let v = self.pop(bus); self.a = self.set_zn(v); 4 }
            0x08 => { self.push(bus, self.p | FLAG_B | FLAG_U); 3 }
            0x28 => { let v = self.pop(bus); self.p = (v & !FLAG_B) | FLAG_U; 4 }
            0xE8 => { self.x = self.set_zn(self.x.wrapping_add(1)); 2 } 0xC8 => { self.y = self.set_zn(self.y.wrapping_add(1)); 2 }
            0xCA => { self.x = self.set_zn(self.x.wrapping_sub(1)); 2 } 0x88 => { self.y = self.set_zn(self.y.wrapping_sub(1)); 2 }
            0x4C => { self.pc = self.fetch16(bus); 3 }
            0x6C => { let p = self.fetch16(bus); let hi = (p & 0xFF00) | ((p + 1) & 0x00FF); self.pc = (bus.read(p) as u16) | ((bus.read(hi) as u16) << 8); 5 }
            0x20 => { let t = self.fetch16(bus); self.push16(bus, self.pc.wrapping_sub(1)); self.pc = t; 6 }
            0x60 => { self.pc = self.pop16(bus).wrapping_add(1); 6 }
            0x40 => { let v = self.pop(bus); self.p = (v & !FLAG_B) | FLAG_U; self.pc = self.pop16(bus); 6 }
            0x10 => self.branch(bus, !self.flag(FLAG_N)), 0x30 => self.branch(bus, self.flag(FLAG_N)),
            0x50 => self.branch(bus, !self.flag(FLAG_V)), 0x70 => self.branch(bus, self.flag(FLAG_V)),
            0x90 => self.branch(bus, !self.flag(FLAG_C)), 0xB0 => self.branch(bus, self.flag(FLAG_C)),
            0xD0 => self.branch(bus, !self.flag(FLAG_Z)), 0xF0 => self.branch(bus, self.flag(FLAG_Z)),
            0x0A => { self.a = self.asl(self.a); 2 } 0x4A => { self.a = self.lsr(self.a); 2 }
            0x2A => { self.a = self.rol(self.a); 2 } 0x6A => { self.a = self.ror(self.a); 2 }
            0xE0 => { let (a, _) = self.addr(bus, Mode::Imm); let v = bus.read(a); self.cmp(self.x, v); 2 }
            0xE4 => { let (a, _) = self.addr(bus, Mode::Zp); let v = bus.read(a); self.cmp(self.x, v); 3 }
            0xEC => { let (a, _) = self.addr(bus, Mode::Abs); let v = bus.read(a); self.cmp(self.x, v); 4 }
            0xC0 => { let (a, _) = self.addr(bus, Mode::Imm); let v = bus.read(a); self.cmp(self.y, v); 2 }
            0xC4 => { let (a, _) = self.addr(bus, Mode::Zp); let v = bus.read(a); self.cmp(self.y, v); 3 }
            0xCC => { let (a, _) = self.addr(bus, Mode::Abs); let v = bus.read(a); self.cmp(self.y, v); 4 }
            0x24 => { let (a, _) = self.addr(bus, Mode::Zp); let v = bus.read(a); self.set_flag(FLAG_Z, (self.a & v) == 0); self.set_flag(FLAG_V, (v & 0x40) != 0); self.set_flag(FLAG_N, (v & 0x80) != 0); 3 }
            0x2C => { let (a, _) = self.addr(bus, Mode::Abs); let v = bus.read(a); self.set_flag(FLAG_Z, (self.a & v) == 0); self.set_flag(FLAG_V, (v & 0x40) != 0); self.set_flag(FLAG_N, (v & 0x80) != 0); 4 }
            _ => 2,
        }
    }
}

impl Default for Cpu { fn default() -> Self { Self::new() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn executes_6502_math_and_store() {
        let mut bus = Bus::new();
        let mut cpu = Cpu::new();
        cpu.pc = 0x0200;
        let prog = [0xA9, 10, 0x18, 0x69, 5, 0x85, 0x10];
        for (i, b) in prog.iter().enumerate() { bus.write(0x0200 + i as u16, *b); }
        for _ in 0..4 { cpu.step(&mut bus); }
        assert_eq!(cpu.a, 15);
        assert_eq!(bus.read(0x0010), 15);
    }
}

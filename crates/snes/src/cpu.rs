use crate::bus::Bus;

pub const FLAG_C: u8 = 0x01;
pub const FLAG_Z: u8 = 0x02;
pub const FLAG_I: u8 = 0x04;
pub const FLAG_D: u8 = 0x08;
pub const FLAG_X: u8 = 0x10;
pub const FLAG_M: u8 = 0x20;
pub const FLAG_V: u8 = 0x40;
pub const FLAG_N: u8 = 0x80;

pub struct Cpu {
    pub a: u16, pub x: u16, pub y: u16, pub sp: u16, pub dp: u16,
    pub dbr: u8, pub pbr: u8, pub pc: u16, pub p: u8, pub emu: bool,
}

impl Cpu {
    pub fn new() -> Self { Self { a: 0, x: 0, y: 0, sp: 0x01FF, dp: 0, dbr: 0, pbr: 0, pc: 0x8000, p: 0x34, emu: true } }
    pub fn reset(&mut self, bus: &mut Bus) { *self = Self::new(); self.pc = bus.read16(0, 0xFFFC); }
    pub fn m16(&self) -> bool { !self.emu && (self.p & FLAG_M) == 0 }
    pub fn x16(&self) -> bool { !self.emu && (self.p & FLAG_X) == 0 }
    pub fn flag(&self, m: u8) -> bool { (self.p & m) != 0 }
    pub fn set_flag(&mut self, m: u8, on: bool) { if on { self.p |= m; } else { self.p &= !m; } }
    fn set_p(&mut self, v: u8) {
        self.p = if self.emu { v | 0x30 } else { v };
        if !self.x16() { self.x &= 0xFF; self.y &= 0xFF; }
    }
    fn set_zn(&mut self, v: u16, is16: bool) -> u16 {
        let m = if is16 { v } else { v & 0xFF };
        self.set_flag(FLAG_Z, m == 0);
        self.set_flag(FLAG_N, (m & if is16 { 0x8000 } else { 0x80 }) != 0);
        m
    }
    fn fetch8(&mut self, bus: &mut Bus) -> u8 { let v = bus.read(self.pbr, self.pc); self.pc = self.pc.wrapping_add(1); v }
    fn fetch16(&mut self, bus: &mut Bus) -> u16 { (self.fetch8(bus) as u16) | ((self.fetch8(bus) as u16) << 8) }
    fn push8(&mut self, bus: &mut Bus, v: u8) { bus.write(0, self.sp, v); self.sp = if self.emu { 0x0100 | (self.sp.wrapping_sub(1) & 0xFF) } else { self.sp.wrapping_sub(1) }; }
    fn pop8(&mut self, bus: &mut Bus) -> u8 { self.sp = if self.emu { 0x0100 | (self.sp.wrapping_add(1) & 0xFF) } else { self.sp.wrapping_add(1) }; bus.read(0, self.sp) }
    fn push16(&mut self, bus: &mut Bus, v: u16) { self.push8(bus, (v >> 8) as u8); self.push8(bus, v as u8); }
    fn pop16(&mut self, bus: &mut Bus) -> u16 { (self.pop8(bus) as u16) | ((self.pop8(bus) as u16) << 8) }

    pub fn nmi(&mut self, bus: &mut Bus) -> u32 {
        if !self.emu { self.push8(bus, self.pbr); }
        self.push16(bus, self.pc);
        self.push8(bus, self.p);
        self.set_flag(FLAG_I, true); self.set_flag(FLAG_D, false);
        self.pbr = 0; self.pc = bus.read16(0, if self.emu { 0xFFFA } else { 0xFFEA }); 8
    }

    fn r_w(&self, bus: &mut Bus, b: u8, a: u16, is16: bool) -> u16 {
        let lo = bus.read(b, a) as u16; if is16 { lo | ((bus.read(b, a.wrapping_add(1)) as u16) << 8) } else { lo }
    }
    fn w_w(&self, bus: &mut Bus, b: u8, a: u16, v: u16, is16: bool) {
        bus.write(b, a, v as u8); if is16 { bus.write(b, a.wrapping_add(1), (v >> 8) as u8); }
    }
    fn set_a(&mut self, v: u16) { let m = self.m16(); let r = self.set_zn(v, m); self.a = if m { r } else { (self.a & 0xFF00) | r }; }
    fn adc(&mut self, v: u16) {
        if self.m16() {
            let s = (self.a as u32) + (v as u32) + u32::from(self.flag(FLAG_C)); let r = s as u16;
            self.set_flag(FLAG_C, s > 0xFFFF); self.set_flag(FLAG_V, (!(self.a ^ v) & (self.a ^ r) & 0x8000) != 0); self.a = self.set_zn(r, true);
        } else {
            let (a, b) = (self.a & 0xFF, v & 0xFF); let s = a + b + u16::from(self.flag(FLAG_C)); let r = s & 0xFF;
            self.set_flag(FLAG_C, s > 0xFF); self.set_flag(FLAG_V, (!(a ^ b) & (a ^ r) & 0x80) != 0); self.a = (self.a & 0xFF00) | self.set_zn(r, false);
        }
    }
    fn sbc(&mut self, v: u16) { self.adc(!v); }
    fn and_op(&mut self, v: u16) { let r = self.a & v; self.set_a(r); }
    fn ora_op(&mut self, v: u16) { let r = self.a | v; self.set_a(r); }
    fn eor_op(&mut self, v: u16) { let r = self.a ^ v; self.set_a(r); }
    fn cmp(&mut self, reg: u16, v: u16, is16: bool) {
        let (r, vv) = if is16 { (reg, v) } else { (reg & 0xFF, v & 0xFF) };
        self.set_flag(FLAG_C, r >= vv); self.set_zn(r.wrapping_sub(vv), is16);
    }
    fn cmp_a(&mut self, v: u16) { let m = self.m16(); self.cmp(self.a, v, m); }
    fn inc_m(&mut self, v: u16) -> u16 { let m = self.m16(); self.set_zn(v.wrapping_add(1), m) }
    fn dec_m(&mut self, v: u16) -> u16 { let m = self.m16(); self.set_zn(v.wrapping_sub(1), m) }
    fn asl(&mut self, v: u16) -> u16 { let m = self.m16(); self.set_flag(FLAG_C, (v & if m { 0x8000 } else { 0x80 }) != 0); self.set_zn(v << 1, m) }
    fn lsr(&mut self, v: u16) -> u16 { let m = self.m16(); let vv = if m { v } else { v & 0xFF }; self.set_flag(FLAG_C, (vv & 1) != 0); self.set_zn(vv >> 1, m) }
    fn rol(&mut self, v: u16) -> u16 { let (m, c) = (self.m16(), u16::from(self.flag(FLAG_C))); self.set_flag(FLAG_C, (v & if m { 0x8000 } else { 0x80 }) != 0); self.set_zn((v << 1) | c, m) }
    fn ror(&mut self, v: u16) -> u16 { let (m, c) = (self.m16(), u16::from(self.flag(FLAG_C)) << if self.m16() { 15 } else { 7 }); let vv = if m { v } else { v & 0xFF }; self.set_flag(FLAG_C, (vv & 1) != 0); self.set_zn((vv >> 1) | c, m) }
    fn branch(&mut self, bus: &mut Bus, cond: bool) -> u32 { let off = self.fetch8(bus) as i8 as i16; if cond { self.pc = self.pc.wrapping_add_signed(off); 3 } else { 2 } }
}

#[derive(Clone, Copy)]
enum Mode { ImmM, ImmX, Dp, Dpx, Dpy, Abs, Abx, Aby, Long, LongX, Izx, Ind, IndY, IndL, IndLY, Sr, SrY }

impl Cpu {
    fn add24(bank: u8, addr: u16, off: u16) -> (u8, u16) {
        let f = (((bank as u32) << 16) | (addr as u32)).wrapping_add(off as u32);
        ((f >> 16) as u8, f as u16)
    }

    fn addr(&mut self, bus: &mut Bus, m: Mode) -> (u8, u16) {
        match m {
            Mode::ImmM => { let a = self.pc; self.pc = self.pc.wrapping_add(if self.m16() { 2 } else { 1 }); (self.pbr, a) }
            Mode::ImmX => { let a = self.pc; self.pc = self.pc.wrapping_add(if self.x16() { 2 } else { 1 }); (self.pbr, a) }
            Mode::Dp => (0, self.dp.wrapping_add(self.fetch8(bus) as u16)),
            Mode::Dpx => (0, self.dp.wrapping_add(self.fetch8(bus) as u16).wrapping_add(self.x)),
            Mode::Dpy => (0, self.dp.wrapping_add(self.fetch8(bus) as u16).wrapping_add(self.y)),
            Mode::Abs => (self.dbr, self.fetch16(bus)),
            Mode::Abx => { let b = self.fetch16(bus); Self::add24(self.dbr, b, self.x) }
            Mode::Aby => { let b = self.fetch16(bus); Self::add24(self.dbr, b, self.y) }
            Mode::Long => { let a = self.fetch16(bus); (self.fetch8(bus), a) }
            Mode::LongX => { let a = self.fetch16(bus); Self::add24(self.fetch8(bus), a, self.x) }
            Mode::Izx => { let d = self.dp.wrapping_add(self.fetch8(bus) as u16).wrapping_add(self.x); (self.dbr, self.r_w(bus, 0, d, true)) }
            Mode::Ind => { let d = self.dp.wrapping_add(self.fetch8(bus) as u16); (self.dbr, self.r_w(bus, 0, d, true)) }
            Mode::IndY => { let d = self.dp.wrapping_add(self.fetch8(bus) as u16); let b = self.r_w(bus, 0, d, true); Self::add24(self.dbr, b, self.y) }
            Mode::IndL => { let d = self.dp.wrapping_add(self.fetch8(bus) as u16); (bus.read(0, d.wrapping_add(2)), self.r_w(bus, 0, d, true)) }
            Mode::IndLY => { let d = self.dp.wrapping_add(self.fetch8(bus) as u16); let b = self.r_w(bus, 0, d, true); Self::add24(bus.read(0, d.wrapping_add(2)), b, self.y) }
            Mode::Sr => (0, self.sp.wrapping_add(self.fetch8(bus) as u16)),
            Mode::SrY => { let d = self.sp.wrapping_add(self.fetch8(bus) as u16); let b = self.r_w(bus, 0, d, true); Self::add24(self.dbr, b, self.y) }
        }
    }

    fn ld_m(&mut self, bus: &mut Bus, m: Mode) -> u16 { let (b, a) = self.addr(bus, m); let m16 = self.m16(); self.r_w(bus, b, a, m16) }
    fn ld_x(&mut self, bus: &mut Bus, m: Mode) -> u16 { let (b, a) = self.addr(bus, m); let x16 = self.x16(); let v = self.r_w(bus, b, a, x16); self.set_zn(v, x16) }
    fn st_m(&mut self, bus: &mut Bus, m: Mode, v: u16) -> u32 { let (b, a) = self.addr(bus, m); let m16 = self.m16(); self.w_w(bus, b, a, v, m16); 4 }
    fn st_x(&mut self, bus: &mut Bus, m: Mode, v: u16) -> u32 { let (b, a) = self.addr(bus, m); let x16 = self.x16(); self.w_w(bus, b, a, v, x16); 4 }
    fn alu(&mut self, bus: &mut Bus, m: Mode, f: fn(&mut Self, u16)) -> u32 { let v = self.ld_m(bus, m); f(self, v); 4 }
    fn rmw(&mut self, bus: &mut Bus, m: Mode, f: fn(&mut Self, u16) -> u16) -> u32 {
        let (b, a) = self.addr(bus, m); let m16 = self.m16(); let v = f(self, self.r_w(bus, b, a, m16)); self.w_w(bus, b, a, v, m16); 6
    }
    pub fn step(&mut self, bus: &mut Bus) -> u32 {
        let op = self.fetch8(bus);
        match op {
            0xA9 => { let v = self.ld_m(bus, Mode::ImmM); self.set_a(v); 4 }
            0xA5 => { let v = self.ld_m(bus, Mode::Dp); self.set_a(v); 4 }
            0xB5 => { let v = self.ld_m(bus, Mode::Dpx); self.set_a(v); 4 }
            0xAD => { let v = self.ld_m(bus, Mode::Abs); self.set_a(v); 4 }
            0xBD => { let v = self.ld_m(bus, Mode::Abx); self.set_a(v); 4 }
            0xB9 => { let v = self.ld_m(bus, Mode::Aby); self.set_a(v); 4 }
            0xAF => { let v = self.ld_m(bus, Mode::Long); self.set_a(v); 4 }
            0xBF => { let v = self.ld_m(bus, Mode::LongX); self.set_a(v); 4 }
            0xA1 => { let v = self.ld_m(bus, Mode::Izx); self.set_a(v); 4 }
            0xB2 => { let v = self.ld_m(bus, Mode::Ind); self.set_a(v); 4 }
            0xB1 => { let v = self.ld_m(bus, Mode::IndY); self.set_a(v); 4 }
            0xA7 => { let v = self.ld_m(bus, Mode::IndL); self.set_a(v); 4 }
            0xB7 => { let v = self.ld_m(bus, Mode::IndLY); self.set_a(v); 4 }
            0xA3 => { let v = self.ld_m(bus, Mode::Sr); self.set_a(v); 4 }
            0xB3 => { let v = self.ld_m(bus, Mode::SrY); self.set_a(v); 4 }
            0xA2 => { self.x = self.ld_x(bus, Mode::ImmX); 3 }
            0xA6 => { self.x = self.ld_x(bus, Mode::Dp); 3 }
            0xB6 => { self.x = self.ld_x(bus, Mode::Dpy); 3 }
            0xAE => { self.x = self.ld_x(bus, Mode::Abs); 3 }
            0xBE => { self.x = self.ld_x(bus, Mode::Aby); 3 }
            0xA0 => { self.y = self.ld_x(bus, Mode::ImmX); 3 }
            0xA4 => { self.y = self.ld_x(bus, Mode::Dp); 3 }
            0xB4 => { self.y = self.ld_x(bus, Mode::Dpx); 3 }
            0xAC => { self.y = self.ld_x(bus, Mode::Abs); 3 }
            0xBC => { self.y = self.ld_x(bus, Mode::Abx); 3 }
            0x85 => self.st_m(bus, Mode::Dp, self.a),
            0x95 => self.st_m(bus, Mode::Dpx, self.a),
            0x8D => self.st_m(bus, Mode::Abs, self.a),
            0x9D => self.st_m(bus, Mode::Abx, self.a),
            0x99 => self.st_m(bus, Mode::Aby, self.a),
            0x8F => self.st_m(bus, Mode::Long, self.a),
            0x9F => self.st_m(bus, Mode::LongX, self.a),
            0x81 => self.st_m(bus, Mode::Izx, self.a),
            0x92 => self.st_m(bus, Mode::Ind, self.a),
            0x91 => self.st_m(bus, Mode::IndY, self.a),
            0x87 => self.st_m(bus, Mode::IndL, self.a),
            0x97 => self.st_m(bus, Mode::IndLY, self.a),
            0x83 => self.st_m(bus, Mode::Sr, self.a),
            0x93 => self.st_m(bus, Mode::SrY, self.a),
            0x86 => self.st_x(bus, Mode::Dp, self.x),
            0x96 => self.st_x(bus, Mode::Dpy, self.x),
            0x8E => self.st_x(bus, Mode::Abs, self.x),
            0x84 => self.st_x(bus, Mode::Dp, self.y),
            0x94 => self.st_x(bus, Mode::Dpx, self.y),
            0x8C => self.st_x(bus, Mode::Abs, self.y),
            0x64 => self.st_m(bus, Mode::Dp, 0),
            0x74 => self.st_m(bus, Mode::Dpx, 0),
            0x9C => self.st_m(bus, Mode::Abs, 0),
            0x9E => self.st_m(bus, Mode::Abx, 0),
            0x09 => self.alu(bus, Mode::ImmM, Self::ora_op),
            0x05 => self.alu(bus, Mode::Dp, Self::ora_op),
            0x15 => self.alu(bus, Mode::Dpx, Self::ora_op),
            0x0D => self.alu(bus, Mode::Abs, Self::ora_op),
            0x1D => self.alu(bus, Mode::Abx, Self::ora_op),
            0x19 => self.alu(bus, Mode::Aby, Self::ora_op),
            0x0F => self.alu(bus, Mode::Long, Self::ora_op),
            0x1F => self.alu(bus, Mode::LongX, Self::ora_op),
            0x01 => self.alu(bus, Mode::Izx, Self::ora_op),
            0x12 => self.alu(bus, Mode::Ind, Self::ora_op),
            0x11 => self.alu(bus, Mode::IndY, Self::ora_op),
            0x07 => self.alu(bus, Mode::IndL, Self::ora_op),
            0x17 => self.alu(bus, Mode::IndLY, Self::ora_op),
            0x03 => self.alu(bus, Mode::Sr, Self::ora_op),
            0x13 => self.alu(bus, Mode::SrY, Self::ora_op),
            0x29 => self.alu(bus, Mode::ImmM, Self::and_op),
            0x25 => self.alu(bus, Mode::Dp, Self::and_op),
            0x35 => self.alu(bus, Mode::Dpx, Self::and_op),
            0x2D => self.alu(bus, Mode::Abs, Self::and_op),
            0x3D => self.alu(bus, Mode::Abx, Self::and_op),
            0x39 => self.alu(bus, Mode::Aby, Self::and_op),
            0x2F => self.alu(bus, Mode::Long, Self::and_op),
            0x3F => self.alu(bus, Mode::LongX, Self::and_op),
            0x21 => self.alu(bus, Mode::Izx, Self::and_op),
            0x32 => self.alu(bus, Mode::Ind, Self::and_op),
            0x31 => self.alu(bus, Mode::IndY, Self::and_op),
            0x27 => self.alu(bus, Mode::IndL, Self::and_op),
            0x37 => self.alu(bus, Mode::IndLY, Self::and_op),
            0x23 => self.alu(bus, Mode::Sr, Self::and_op),
            0x33 => self.alu(bus, Mode::SrY, Self::and_op),
            0x49 => self.alu(bus, Mode::ImmM, Self::eor_op),
            0x45 => self.alu(bus, Mode::Dp, Self::eor_op),
            0x55 => self.alu(bus, Mode::Dpx, Self::eor_op),
            0x4D => self.alu(bus, Mode::Abs, Self::eor_op),
            0x5D => self.alu(bus, Mode::Abx, Self::eor_op),
            0x59 => self.alu(bus, Mode::Aby, Self::eor_op),
            0x4F => self.alu(bus, Mode::Long, Self::eor_op),
            0x5F => self.alu(bus, Mode::LongX, Self::eor_op),
            0x41 => self.alu(bus, Mode::Izx, Self::eor_op),
            0x52 => self.alu(bus, Mode::Ind, Self::eor_op),
            0x51 => self.alu(bus, Mode::IndY, Self::eor_op),
            0x47 => self.alu(bus, Mode::IndL, Self::eor_op),
            0x57 => self.alu(bus, Mode::IndLY, Self::eor_op),
            0x43 => self.alu(bus, Mode::Sr, Self::eor_op),
            0x53 => self.alu(bus, Mode::SrY, Self::eor_op),
            0x69 => self.alu(bus, Mode::ImmM, Self::adc),
            0x65 => self.alu(bus, Mode::Dp, Self::adc),
            0x75 => self.alu(bus, Mode::Dpx, Self::adc),
            0x6D => self.alu(bus, Mode::Abs, Self::adc),
            0x7D => self.alu(bus, Mode::Abx, Self::adc),
            0x79 => self.alu(bus, Mode::Aby, Self::adc),
            0x6F => self.alu(bus, Mode::Long, Self::adc),
            0x7F => self.alu(bus, Mode::LongX, Self::adc),
            0x61 => self.alu(bus, Mode::Izx, Self::adc),
            0x72 => self.alu(bus, Mode::Ind, Self::adc),
            0x71 => self.alu(bus, Mode::IndY, Self::adc),
            0x67 => self.alu(bus, Mode::IndL, Self::adc),
            0x77 => self.alu(bus, Mode::IndLY, Self::adc),
            0x63 => self.alu(bus, Mode::Sr, Self::adc),
            0x73 => self.alu(bus, Mode::SrY, Self::adc),
            0xC9 => self.alu(bus, Mode::ImmM, Self::cmp_a),
            0xC5 => self.alu(bus, Mode::Dp, Self::cmp_a),
            0xD5 => self.alu(bus, Mode::Dpx, Self::cmp_a),
            0xCD => self.alu(bus, Mode::Abs, Self::cmp_a),
            0xDD => self.alu(bus, Mode::Abx, Self::cmp_a),
            0xD9 => self.alu(bus, Mode::Aby, Self::cmp_a),
            0xCF => self.alu(bus, Mode::Long, Self::cmp_a),
            0xDF => self.alu(bus, Mode::LongX, Self::cmp_a),
            0xC1 => self.alu(bus, Mode::Izx, Self::cmp_a),
            0xD2 => self.alu(bus, Mode::Ind, Self::cmp_a),
            0xD1 => self.alu(bus, Mode::IndY, Self::cmp_a),
            0xC7 => self.alu(bus, Mode::IndL, Self::cmp_a),
            0xD7 => self.alu(bus, Mode::IndLY, Self::cmp_a),
            0xC3 => self.alu(bus, Mode::Sr, Self::cmp_a),
            0xD3 => self.alu(bus, Mode::SrY, Self::cmp_a),
            0xE9 => self.alu(bus, Mode::ImmM, Self::sbc),
            0xE5 => self.alu(bus, Mode::Dp, Self::sbc),
            0xF5 => self.alu(bus, Mode::Dpx, Self::sbc),
            0xED => self.alu(bus, Mode::Abs, Self::sbc),
            0xFD => self.alu(bus, Mode::Abx, Self::sbc),
            0xF9 => self.alu(bus, Mode::Aby, Self::sbc),
            0xEF => self.alu(bus, Mode::Long, Self::sbc),
            0xFF => self.alu(bus, Mode::LongX, Self::sbc),
            0xE1 => self.alu(bus, Mode::Izx, Self::sbc),
            0xF2 => self.alu(bus, Mode::Ind, Self::sbc),
            0xF1 => self.alu(bus, Mode::IndY, Self::sbc),
            0xE7 => self.alu(bus, Mode::IndL, Self::sbc),
            0xF7 => self.alu(bus, Mode::IndLY, Self::sbc),
            0xE3 => self.alu(bus, Mode::Sr, Self::sbc),
            0xF3 => self.alu(bus, Mode::SrY, Self::sbc),
            0xE6 => self.rmw(bus, Mode::Dp, Self::inc_m),
            0xF6 => self.rmw(bus, Mode::Dpx, Self::inc_m),
            0xEE => self.rmw(bus, Mode::Abs, Self::inc_m),
            0xFE => self.rmw(bus, Mode::Abx, Self::inc_m),
            0xC6 => self.rmw(bus, Mode::Dp, Self::dec_m),
            0xD6 => self.rmw(bus, Mode::Dpx, Self::dec_m),
            0xCE => self.rmw(bus, Mode::Abs, Self::dec_m),
            0xDE => self.rmw(bus, Mode::Abx, Self::dec_m),
            0x06 => self.rmw(bus, Mode::Dp, Self::asl),
            0x16 => self.rmw(bus, Mode::Dpx, Self::asl),
            0x0E => self.rmw(bus, Mode::Abs, Self::asl),
            0x1E => self.rmw(bus, Mode::Abx, Self::asl),
            0x46 => self.rmw(bus, Mode::Dp, Self::lsr),
            0x56 => self.rmw(bus, Mode::Dpx, Self::lsr),
            0x4E => self.rmw(bus, Mode::Abs, Self::lsr),
            0x5E => self.rmw(bus, Mode::Abx, Self::lsr),
            0x26 => self.rmw(bus, Mode::Dp, Self::rol),
            0x36 => self.rmw(bus, Mode::Dpx, Self::rol),
            0x2E => self.rmw(bus, Mode::Abs, Self::rol),
            0x3E => self.rmw(bus, Mode::Abx, Self::rol),
            0x66 => self.rmw(bus, Mode::Dp, Self::ror),
            0x76 => self.rmw(bus, Mode::Dpx, Self::ror),
            0x6E => self.rmw(bus, Mode::Abs, Self::ror),
            0x7E => self.rmw(bus, Mode::Abx, Self::ror),
            0xEA => 2,
            0x42 => { let _ = self.fetch8(bus); 2 }
            0x18 => { self.set_flag(FLAG_C, false); 2 } 0x38 => { self.set_flag(FLAG_C, true); 2 }
            0x58 => { self.set_flag(FLAG_I, false); 2 } 0x78 => { self.set_flag(FLAG_I, true); 2 }
            0xB8 => { self.set_flag(FLAG_V, false); 2 } 0xD8 => { self.set_flag(FLAG_D, false); 2 }
            0xF8 => { self.set_flag(FLAG_D, true); 2 }
            0xC2 => { let m = self.fetch8(bus); let p = self.p & !m; self.set_p(p); 3 }
            0xE2 => { let m = self.fetch8(bus); let p = self.p | m; self.set_p(p); 3 }
            0xFB => { let c = self.flag(FLAG_C); self.set_flag(FLAG_C, self.emu); self.emu = c; let p = self.p; self.set_p(p); 2 }
            0xEB => { let lo = self.a & 0xFF; let hi = (self.a >> 8) & 0xFF; self.a = (lo << 8) | hi; self.set_zn(hi, false); 3 }
            0xAA => { let x16 = self.x16(); self.x = self.set_zn(self.a, x16); 2 }
            0x8A => { self.set_a(self.x); 2 }
            0xA8 => { let x16 = self.x16(); self.y = self.set_zn(self.a, x16); 2 }
            0x98 => { self.set_a(self.y); 2 }
            0x9B => { let x16 = self.x16(); self.y = self.set_zn(self.x, x16); 2 }
            0xBB => { let x16 = self.x16(); self.x = self.set_zn(self.y, x16); 2 }
            0xBA => { let x16 = self.x16(); self.x = self.set_zn(self.sp, x16); 2 }
            0x9A => { self.sp = if self.emu { 0x0100 | (self.x & 0xFF) } else { self.x }; 2 }
            0x5B => { self.dp = self.set_zn(self.a, true); 2 } 0x7B => { self.a = self.set_zn(self.dp, true); 2 }
            0x1B => { self.sp = if self.emu { 0x0100 | (self.a & 0xFF) } else { self.a }; 2 }
            0x3B => { self.a = self.set_zn(self.sp, true); 2 }
            0x1A => { let v = self.a.wrapping_add(1); self.set_a(v); 2 } 0x3A => { let v = self.a.wrapping_sub(1); self.set_a(v); 2 }
            0xE8 => { let x16 = self.x16(); self.x = self.set_zn(self.x.wrapping_add(1), x16); 2 }
            0xC8 => { let x16 = self.x16(); self.y = self.set_zn(self.y.wrapping_add(1), x16); 2 }
            0xCA => { let x16 = self.x16(); self.x = self.set_zn(self.x.wrapping_sub(1), x16); 2 }
            0x88 => { let x16 = self.x16(); self.y = self.set_zn(self.y.wrapping_sub(1), x16); 2 }
            0x0A => { let v = self.asl(self.a); self.set_a(v); 2 } 0x4A => { let v = self.lsr(self.a); self.set_a(v); 2 }
            0x2A => { let v = self.rol(self.a); self.set_a(v); 2 } 0x6A => { let v = self.ror(self.a); self.set_a(v); 2 }
            0x48 => if self.m16() { self.push16(bus, self.a); 4 } else { self.push8(bus, self.a as u8); 3 },
            0x68 => { let m = self.m16(); let v = if m { self.pop16(bus) } else { self.pop8(bus) as u16 }; self.set_a(v); 4 }
            0xDA => if self.x16() { self.push16(bus, self.x); 4 } else { self.push8(bus, self.x as u8); 3 },
            0xFA => { let x16 = self.x16(); let v = if x16 { self.pop16(bus) } else { self.pop8(bus) as u16 }; self.x = self.set_zn(v, x16); 4 }
            0x5A => if self.x16() { self.push16(bus, self.y); 4 } else { self.push8(bus, self.y as u8); 3 },
            0x7A => { let x16 = self.x16(); let v = if x16 { self.pop16(bus) } else { self.pop8(bus) as u16 }; self.y = self.set_zn(v, x16); 4 }
            0x08 => { self.push8(bus, self.p); 3 }
            0x28 => { let v = self.pop8(bus); self.set_p(v); 4 }
            0x0B => { self.push16(bus, self.dp); 4 }
            0x2B => { let v = self.pop16(bus); self.dp = self.set_zn(v, true); 5 }
            0x4B => { self.push8(bus, self.pbr); 3 }
            0x8B => { self.push8(bus, self.dbr); 3 }
            0xAB => { let v = self.pop8(bus); self.dbr = v; self.set_zn(v as u16, false); 4 }
            0xF4 => { let v = self.fetch16(bus); self.push16(bus, v); 5 }
            0xD4 => { let d = self.dp.wrapping_add(self.fetch8(bus) as u16); let v = self.r_w(bus, 0, d, true); self.push16(bus, v); 6 }
            0x62 => { let o = self.fetch16(bus) as i16; self.push16(bus, self.pc.wrapping_add_signed(o)); 6 }
            0x80 => self.branch(bus, true),
            0x82 => { let o = self.fetch16(bus) as i16; self.pc = self.pc.wrapping_add_signed(o); 4 }
            0x10 => self.branch(bus, !self.flag(FLAG_N)), 0x30 => self.branch(bus, self.flag(FLAG_N)),
            0x50 => self.branch(bus, !self.flag(FLAG_V)), 0x70 => self.branch(bus, self.flag(FLAG_V)),
            0x90 => self.branch(bus, !self.flag(FLAG_C)), 0xB0 => self.branch(bus, self.flag(FLAG_C)),
            0xD0 => self.branch(bus, !self.flag(FLAG_Z)), 0xF0 => self.branch(bus, self.flag(FLAG_Z)),
            0x4C => { self.pc = self.fetch16(bus); 3 }
            0x5C => { let a = self.fetch16(bus); self.pbr = self.fetch8(bus); self.pc = a; 4 }
            0x6C => { let p = self.fetch16(bus); self.pc = self.r_w(bus, 0, p, true); 5 }
            0x7C => { let p = self.fetch16(bus).wrapping_add(self.x); self.pc = self.r_w(bus, self.pbr, p, true); 6 }
            0xDC => { let p = self.fetch16(bus); self.pc = self.r_w(bus, 0, p, true); self.pbr = bus.read(0, p.wrapping_add(2)); 6 }
            0x20 => { let t = self.fetch16(bus); self.push16(bus, self.pc.wrapping_sub(1)); self.pc = t; 6 }
            0x22 => { let a = self.fetch16(bus); let b = self.fetch8(bus); self.push8(bus, self.pbr); self.push16(bus, self.pc.wrapping_sub(1)); self.pbr = b; self.pc = a; 8 }
            0xFC => { let p = self.fetch16(bus).wrapping_add(self.x); self.push16(bus, self.pc.wrapping_sub(1)); self.pc = self.r_w(bus, self.pbr, p, true); 8 }
            0x60 => { self.pc = self.pop16(bus).wrapping_add(1); 6 }
            0x6B => { self.pc = self.pop16(bus).wrapping_add(1); self.pbr = self.pop8(bus); 6 }
            0x40 => { let p = self.pop8(bus); self.set_p(p); self.pc = self.pop16(bus); if !self.emu { self.pbr = self.pop8(bus); } 6 }
            0xE0 => { let v = self.ld_x(bus, Mode::ImmX); self.cmp(self.x, v, self.x16()); 3 }
            0xE4 => { let (b, a) = self.addr(bus, Mode::Dp); let x16 = self.x16(); let v = self.r_w(bus, b, a, x16); self.cmp(self.x, v, x16); 3 }
            0xEC => { let (b, a) = self.addr(bus, Mode::Abs); let x16 = self.x16(); let v = self.r_w(bus, b, a, x16); self.cmp(self.x, v, x16); 4 }
            0xC0 => { let (b, a) = self.addr(bus, Mode::ImmX); let x16 = self.x16(); let v = self.r_w(bus, b, a, x16); self.cmp(self.y, v, x16); 3 }
            0xC4 => { let (b, a) = self.addr(bus, Mode::Dp); let x16 = self.x16(); let v = self.r_w(bus, b, a, x16); self.cmp(self.y, v, x16); 3 }
            0xCC => { let (b, a) = self.addr(bus, Mode::Abs); let x16 = self.x16(); let v = self.r_w(bus, b, a, x16); self.cmp(self.y, v, x16); 4 }
            0x89 => { let m16 = self.m16(); let v = self.ld_m(bus, Mode::ImmM); self.set_flag(FLAG_Z, (self.a & v & if m16 { 0xFFFF } else { 0xFF }) == 0); 3 }
            0x24 | 0x34 | 0x2C | 0x3C => {
                let md = match op { 0x24 => Mode::Dp, 0x34 => Mode::Dpx, 0x2C => Mode::Abs, _ => Mode::Abx };
                let m16 = self.m16(); let v = self.ld_m(bus, md);
                self.set_flag(FLAG_Z, (self.a & v & if m16 { 0xFFFF } else { 0xFF }) == 0);
                self.set_flag(FLAG_V, (v & if m16 { 0x4000 } else { 0x40 }) != 0);
                self.set_flag(FLAG_N, (v & if m16 { 0x8000 } else { 0x80 }) != 0); 4
            }
            0x54 | 0x44 => {
                let (dst, src) = (self.fetch8(bus), self.fetch8(bus)); self.dbr = dst;
                let (d, n) = (if op == 0x54 { 1u16 } else { 0xFFFF }, (self.a as u32) + 1);
                loop {
                    let b = bus.read(src, self.x); bus.write(dst, self.y, b);
                    self.x = self.x.wrapping_add(d); self.y = self.y.wrapping_add(d);
                    if !self.x16() { self.x &= 0xFF; self.y &= 0xFF; }
                    self.a = self.a.wrapping_sub(1); if self.a == 0xFFFF { break; }
                }
                n * 7
            }
            _ => 2,
        }
    }
}

impl Default for Cpu { fn default() -> Self { Self::new() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn enters_native_16bit_mode_and_adds() {
        let mut bus = Bus::new();
        let mut cpu = Cpu::new();
        cpu.pc = 0x0200;
        // CLC; XCE; REP #$20; LDA #$1234; ADC #$0001
        let prog = [0x18, 0xFB, 0x18, 0xC2, 0x20, 0xA9, 0x34, 0x12, 0x69, 0x01, 0x00];
        for (i, b) in prog.iter().enumerate() { bus.write(0, 0x0200 + i as u16, *b); }
        for _ in 0..6 { cpu.step(&mut bus); }
        assert!(!cpu.emu); assert!(cpu.m16()); assert_eq!(cpu.a, 0x1235);
    }
}

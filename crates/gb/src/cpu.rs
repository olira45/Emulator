use crate::bus::Bus;

pub const FLAG_Z: u8 = 0b1000_0000;
pub const FLAG_N: u8 = 0b0100_0000;
pub const FLAG_H: u8 = 0b0010_0000;
pub const FLAG_C: u8 = 0b0001_0000;

pub struct Cpu {
    pub a: u8,
    pub f: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    pub sp: u16,
    pub pc: u16,
    pub ime: bool,
    pub halted: bool,
}

impl Cpu {
    pub fn new() -> Self {
        Self {
            a: 0x01,
            f: 0xB0,
            b: 0x00,
            c: 0x13,
            d: 0x00,
            e: 0xD8,
            h: 0x01,
            l: 0x4D,
            sp: 0xFFFE,
            pc: 0x0100,
            ime: false,
            halted: false,
        }
    }

    pub fn af(&self) -> u16 { ((self.a as u16) << 8) | (self.f as u16) }
    pub fn bc(&self) -> u16 { ((self.b as u16) << 8) | (self.c as u16) }
    pub fn de(&self) -> u16 { ((self.d as u16) << 8) | (self.e as u16) }
    pub fn hl(&self) -> u16 { ((self.h as u16) << 8) | (self.l as u16) }

    pub fn set_af(&mut self, v: u16) { self.a = (v >> 8) as u8; self.f = (v as u8) & 0xF0; }
    pub fn set_bc(&mut self, v: u16) { self.b = (v >> 8) as u8; self.c = v as u8; }
    pub fn set_de(&mut self, v: u16) { self.d = (v >> 8) as u8; self.e = v as u8; }
    pub fn set_hl(&mut self, v: u16) { self.h = (v >> 8) as u8; self.l = v as u8; }

    pub fn flag(&self, mask: u8) -> bool { (self.f & mask) != 0 }
    pub fn set_flag(&mut self, mask: u8, on: bool) {
        if on { self.f |= mask; } else { self.f &= !mask; }
    }

    pub fn fetch8(&mut self, bus: &Bus) -> u8 {
        let val = bus.read(self.pc);
        self.pc = self.pc.wrapping_add(1);
        val
    }

    pub fn fetch16(&mut self, bus: &Bus) -> u16 {
        let lo = self.fetch8(bus) as u16;
        let hi = self.fetch8(bus) as u16;
        (hi << 8) | lo
    }

    pub fn step(&mut self, bus: &mut Bus) -> u32 {
        if let Some(cycles) = self.handle_interrupts(bus) {
            return cycles;
        }
        if self.halted {
            return 4;
        }

        let op = self.fetch8(bus);
        match op {
            0x00 => 4,
            0x10 => { let _ = self.fetch8(bus); if bus.is_cgb() && bus.cgb.speed_armed { bus.cgb.double_speed = !bus.cgb.double_speed; bus.cgb.speed_armed = false; } 4 }
            0x01 => { let v = self.fetch16(bus); self.set_bc(v); 12 }
            0x11 => { let v = self.fetch16(bus); self.set_de(v); 12 }
            0x21 => { let v = self.fetch16(bus); self.set_hl(v); 12 }
            0x31 => { self.sp = self.fetch16(bus); 12 }

            0x03 => { self.set_bc(self.bc().wrapping_add(1)); 8 }
            0x13 => { self.set_de(self.de().wrapping_add(1)); 8 }
            0x23 => { self.set_hl(self.hl().wrapping_add(1)); 8 }
            0x33 => { self.sp = self.sp.wrapping_add(1); 8 }

            0x0B => { self.set_bc(self.bc().wrapping_sub(1)); 8 }
            0x1B => { self.set_de(self.de().wrapping_sub(1)); 8 }
            0x2B => { self.set_hl(self.hl().wrapping_sub(1)); 8 }
            0x3B => { self.sp = self.sp.wrapping_sub(1); 8 }

            0x09 => { self.add_hl(self.bc()); 8 }
            0x19 => { self.add_hl(self.de()); 8 }
            0x29 => { self.add_hl(self.hl()); 8 }
            0x39 => { self.add_hl(self.sp); 8 }

            0x04 | 0x0C | 0x14 | 0x1C | 0x24 | 0x2C | 0x34 | 0x3C => self.inc8(bus, (op >> 3) & 7),
            0x05 | 0x0D | 0x15 | 0x1D | 0x25 | 0x2D | 0x35 | 0x3D => self.dec8(bus, (op >> 3) & 7),

            0x06 | 0x0E | 0x16 | 0x1E | 0x26 | 0x2E | 0x36 | 0x3E => {
                let dst = (op >> 3) & 7;
                let v = self.fetch8(bus);
                self.write_r8(bus, dst, v);
                if dst == 6 { 12 } else { 8 }
            }

            0x02 => { bus.write(self.bc(), self.a); 8 }
            0x12 => { bus.write(self.de(), self.a); 8 }
            0x0A => { self.a = bus.read(self.bc()); 8 }
            0x1A => { self.a = bus.read(self.de()); 8 }
            0x08 => { let a = self.fetch16(bus); bus.write16(a, self.sp); 20 }

            0x22 => { let a = self.hl(); bus.write(a, self.a); self.set_hl(a.wrapping_add(1)); 8 }
            0x2A => { let a = self.hl(); self.a = bus.read(a); self.set_hl(a.wrapping_add(1)); 8 }
            0x32 => { let a = self.hl(); bus.write(a, self.a); self.set_hl(a.wrapping_sub(1)); 8 }
            0x3A => { let a = self.hl(); self.a = bus.read(a); self.set_hl(a.wrapping_sub(1)); 8 }

            0x07 => {
                let c = (self.a >> 7) != 0;
                self.a = self.a.rotate_left(1);
                self.f = if c { FLAG_C } else { 0 };
                4
            }
            0x0F => {
                let c = (self.a & 1) != 0;
                self.a = self.a.rotate_right(1);
                self.f = if c { FLAG_C } else { 0 };
                4
            }
            0x17 => {
                let old_c = u8::from(self.flag(FLAG_C));
                let c = (self.a >> 7) != 0;
                self.a = (self.a << 1) | old_c;
                self.f = if c { FLAG_C } else { 0 };
                4
            }
            0x1F => {
                let old_c = u8::from(self.flag(FLAG_C)) << 7;
                let c = (self.a & 1) != 0;
                self.a = (self.a >> 1) | old_c;
                self.f = if c { FLAG_C } else { 0 };
                4
            }
            0x27 => self.daa(),
            0x2F => { self.a = !self.a; self.set_flag(FLAG_N, true); self.set_flag(FLAG_H, true); 4 }
            0x37 => { self.set_flag(FLAG_N, false); self.set_flag(FLAG_H, false); self.set_flag(FLAG_C, true); 4 }
            0x3F => { let c = !self.flag(FLAG_C); self.set_flag(FLAG_N, false); self.set_flag(FLAG_H, false); self.set_flag(FLAG_C, c); 4 }

            0x76 => { self.halted = true; 4 }
            0x40..=0x7F => {
                let dst = (op >> 3) & 7;
                let src = op & 7;
                let v = self.read_r8(bus, src);
                self.write_r8(bus, dst, v);
                if dst == 6 || src == 6 { 8 } else { 4 }
            }

            0x80..=0xBF => {
                let src = op & 7;
                let v = self.read_r8(bus, src);
                self.alu((op >> 3) & 7, v);
                if src == 6 { 8 } else { 4 }
            }
            0xC6 | 0xCE | 0xD6 | 0xDE | 0xE6 | 0xEE | 0xF6 | 0xFE => {
                let v = self.fetch8(bus);
                self.alu((op >> 3) & 7, v);
                8
            }

            0x18 => self.jr(bus, true),
            0x20 => self.jr(bus, !self.flag(FLAG_Z)),
            0x28 => self.jr(bus, self.flag(FLAG_Z)),
            0x30 => self.jr(bus, !self.flag(FLAG_C)),
            0x38 => self.jr(bus, self.flag(FLAG_C)),

            0xC3 => self.jp(bus, true),
            0xC2 => self.jp(bus, !self.flag(FLAG_Z)),
            0xCA => self.jp(bus, self.flag(FLAG_Z)),
            0xD2 => self.jp(bus, !self.flag(FLAG_C)),
            0xDA => self.jp(bus, self.flag(FLAG_C)),
            0xE9 => { self.pc = self.hl(); 4 }

            0xCD => self.call(bus, true),
            0xC4 => self.call(bus, !self.flag(FLAG_Z)),
            0xCC => self.call(bus, self.flag(FLAG_Z)),
            0xD4 => self.call(bus, !self.flag(FLAG_C)),
            0xDC => self.call(bus, self.flag(FLAG_C)),

            0xC9 => { self.pc = self.pop16(bus); 16 }
            0xD9 => { self.pc = self.pop16(bus); self.ime = true; 16 }
            0xC0 => self.ret(bus, !self.flag(FLAG_Z)),
            0xC8 => self.ret(bus, self.flag(FLAG_Z)),
            0xD0 => self.ret(bus, !self.flag(FLAG_C)),
            0xD8 => self.ret(bus, self.flag(FLAG_C)),

            0xC7 | 0xCF | 0xD7 | 0xDF | 0xE7 | 0xEF | 0xF7 | 0xFF => {
                self.push16(bus, self.pc);
                self.pc = (op & 0x38) as u16;
                16
            }

            0xC5 => { self.push16(bus, self.bc()); 16 }
            0xD5 => { self.push16(bus, self.de()); 16 }
            0xE5 => { self.push16(bus, self.hl()); 16 }
            0xF5 => { self.push16(bus, self.af()); 16 }
            0xC1 => { let v = self.pop16(bus); self.set_bc(v); 12 }
            0xD1 => { let v = self.pop16(bus); self.set_de(v); 12 }
            0xE1 => { let v = self.pop16(bus); self.set_hl(v); 12 }
            0xF1 => { let v = self.pop16(bus); self.set_af(v); 12 }

            0xE0 => { let a = 0xFF00 | self.fetch8(bus) as u16; bus.write(a, self.a); 12 }
            0xF0 => { let a = 0xFF00 | self.fetch8(bus) as u16; self.a = bus.read(a); 12 }
            0xE2 => { bus.write(0xFF00 | self.c as u16, self.a); 8 }
            0xF2 => { self.a = bus.read(0xFF00 | self.c as u16); 8 }
            0xEA => { let a = self.fetch16(bus); bus.write(a, self.a); 16 }
            0xFA => { let a = self.fetch16(bus); self.a = bus.read(a); 16 }

            0xE8 => { self.sp = self.add_sp_signed(bus); 16 }
            0xF8 => { let v = self.add_sp_signed(bus); self.set_hl(v); 12 }
            0xF9 => { self.sp = self.hl(); 8 }

            0xCB => self.step_cb(bus),
            0xF3 => { self.ime = false; 4 }
            0xFB => { self.ime = true; 4 }

            _ => 4,
        }
    }

    fn handle_interrupts(&mut self, bus: &mut Bus) -> Option<u32> {
        let pending = bus.ie & bus.io[0x0F] & 0x1F;
        if pending == 0 {
            return None;
        }
        self.halted = false;
        if !self.ime {
            return None;
        }
        let bit = pending.trailing_zeros() as u8;
        bus.io[0x0F] &= !(1 << bit);
        self.ime = false;
        self.push16(bus, self.pc);
        self.pc = 0x0040 + (bit as u16) * 8;
        Some(20)
    }

    fn step_cb(&mut self, bus: &mut Bus) -> u32 {
        let cb = self.fetch8(bus);
        let r = cb & 7;
        let bit = (cb >> 3) & 7;
        let v = self.read_r8(bus, r);

        match cb >> 6 {
            0 => {
                let (res, c) = match bit {
                    0 => (v.rotate_left(1), (v >> 7) != 0),
                    1 => (v.rotate_right(1), (v & 1) != 0),
                    2 => ((v << 1) | u8::from(self.flag(FLAG_C)), (v >> 7) != 0),
                    3 => ((v >> 1) | (u8::from(self.flag(FLAG_C)) << 7), (v & 1) != 0),
                    4 => (v << 1, (v >> 7) != 0),
                    5 => ((v >> 1) | (v & 0x80), (v & 1) != 0),
                    6 => ((v >> 4) | (v << 4), false),
                    7 => (v >> 1, (v & 1) != 0),
                    _ => unreachable!(),
                };
                self.write_r8(bus, r, res);
                self.f = 0;
                self.set_flag(FLAG_Z, res == 0);
                self.set_flag(FLAG_C, c);
                if r == 6 { 16 } else { 8 }
            }
            1 => {
                self.set_flag(FLAG_Z, (v & (1 << bit)) == 0);
                self.set_flag(FLAG_N, false);
                self.set_flag(FLAG_H, true);
                if r == 6 { 12 } else { 8 }
            }
            2 => {
                self.write_r8(bus, r, v & !(1 << bit));
                if r == 6 { 16 } else { 8 }
            }
            3 => {
                self.write_r8(bus, r, v | (1 << bit));
                if r == 6 { 16 } else { 8 }
            }
            _ => unreachable!(),
        }
    }

    fn read_r8(&self, bus: &Bus, idx: u8) -> u8 {
        match idx {
            0 => self.b,
            1 => self.c,
            2 => self.d,
            3 => self.e,
            4 => self.h,
            5 => self.l,
            6 => bus.read(self.hl()),
            7 => self.a,
            _ => unreachable!(),
        }
    }

    fn write_r8(&mut self, bus: &mut Bus, idx: u8, val: u8) {
        match idx {
            0 => self.b = val,
            1 => self.c = val,
            2 => self.d = val,
            3 => self.e = val,
            4 => self.h = val,
            5 => self.l = val,
            6 => bus.write(self.hl(), val),
            7 => self.a = val,
            _ => unreachable!(),
        }
    }

    fn inc8(&mut self, bus: &mut Bus, idx: u8) -> u32 {
        let v = self.read_r8(bus, idx);
        let res = v.wrapping_add(1);
        self.write_r8(bus, idx, res);
        self.set_flag(FLAG_Z, res == 0);
        self.set_flag(FLAG_N, false);
        self.set_flag(FLAG_H, (v & 0x0F) == 0x0F);
        if idx == 6 { 12 } else { 4 }
    }

    fn dec8(&mut self, bus: &mut Bus, idx: u8) -> u32 {
        let v = self.read_r8(bus, idx);
        let res = v.wrapping_sub(1);
        self.write_r8(bus, idx, res);
        self.set_flag(FLAG_Z, res == 0);
        self.set_flag(FLAG_N, true);
        self.set_flag(FLAG_H, (v & 0x0F) == 0);
        if idx == 6 { 12 } else { 4 }
    }

    fn add_hl(&mut self, v: u16) {
        let hl = self.hl();
        let res = (hl as u32) + (v as u32);
        self.set_hl(res as u16);
        self.set_flag(FLAG_N, false);
        self.set_flag(FLAG_H, (hl & 0x0FFF) + (v & 0x0FFF) > 0x0FFF);
        self.set_flag(FLAG_C, res > 0xFFFF);
    }

    fn add_sp_signed(&mut self, bus: &Bus) -> u16 {
        let offset = self.fetch8(bus) as i8 as i16 as u16;
        let sp = self.sp;
        self.set_flag(FLAG_Z, false);
        self.set_flag(FLAG_N, false);
        self.set_flag(FLAG_H, (sp & 0x0F) + (offset & 0x0F) > 0x0F);
        self.set_flag(FLAG_C, (sp & 0xFF) + (offset & 0xFF) > 0xFF);
        sp.wrapping_add(offset)
    }

    fn alu(&mut self, op: u8, v: u8) {
        let a = self.a;
        match op {
            0 | 1 => {
                let c = if op == 1 && self.flag(FLAG_C) { 1u8 } else { 0 };
                let res = (a as u16) + (v as u16) + (c as u16);
                self.a = res as u8;
                self.set_flag(FLAG_Z, self.a == 0);
                self.set_flag(FLAG_N, false);
                self.set_flag(FLAG_H, (a & 0x0F) + (v & 0x0F) + c > 0x0F);
                self.set_flag(FLAG_C, res > 0xFF);
            }
            2 | 3 | 7 => {
                let c = if op == 3 && self.flag(FLAG_C) { 1i32 } else { 0 };
                let res = (a as i32) - (v as i32) - c;
                if op != 7 { self.a = res as u8; }
                self.set_flag(FLAG_Z, (res as u8) == 0);
                self.set_flag(FLAG_N, true);
                self.set_flag(FLAG_H, ((a & 0x0F) as i32) - ((v & 0x0F) as i32) - c < 0);
                self.set_flag(FLAG_C, res < 0);
            }
            4 => { self.a &= v; self.f = if self.a == 0 { FLAG_Z | FLAG_H } else { FLAG_H }; }
            5 => { self.a ^= v; self.f = if self.a == 0 { FLAG_Z } else { 0 }; }
            6 => { self.a |= v; self.f = if self.a == 0 { FLAG_Z } else { 0 }; }
            _ => unreachable!(),
        }
    }

    fn daa(&mut self) -> u32 {
        let mut adjust = 0u8;
        let mut carry = false;
        if self.flag(FLAG_H) || (!self.flag(FLAG_N) && (self.a & 0x0F) > 0x09) { adjust |= 0x06; }
        if self.flag(FLAG_C) || (!self.flag(FLAG_N) && self.a > 0x99) { adjust |= 0x60; carry = true; }
        self.a = if self.flag(FLAG_N) { self.a.wrapping_sub(adjust) } else { self.a.wrapping_add(adjust) };
        self.set_flag(FLAG_Z, self.a == 0);
        self.set_flag(FLAG_H, false);
        self.set_flag(FLAG_C, carry);
        4
    }

    fn push16(&mut self, bus: &mut Bus, v: u16) {
        self.sp = self.sp.wrapping_sub(2);
        bus.write16(self.sp, v);
    }

    fn pop16(&mut self, bus: &Bus) -> u16 {
        let v = bus.read16(self.sp);
        self.sp = self.sp.wrapping_add(2);
        v
    }

    fn jr(&mut self, bus: &Bus, cond: bool) -> u32 {
        let offset = self.fetch8(bus) as i8 as i16;
        if cond { self.pc = self.pc.wrapping_add_signed(offset); 12 } else { 8 }
    }

    fn jp(&mut self, bus: &Bus, cond: bool) -> u32 {
        let addr = self.fetch16(bus);
        if cond { self.pc = addr; 16 } else { 12 }
    }

    fn call(&mut self, bus: &mut Bus, cond: bool) -> u32 {
        let addr = self.fetch16(bus);
        if cond { self.push16(bus, self.pc); self.pc = addr; 24 } else { 12 }
    }

    fn ret(&mut self, bus: &Bus, cond: bool) -> u32 {
        if cond { self.pc = self.pop16(bus); 20 } else { 8 }
    }
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_basic_program() {
        let mut bus = Bus::new();
        let mut cpu = Cpu::new();
        cpu.pc = 0xC000;

        let program = [0x3E, 0x42, 0x21, 0x00, 0xC1, 0x22, 0x76];
        for (i, byte) in program.iter().enumerate() {
            bus.write(0xC000 + i as u16, *byte);
        }
        for _ in 0..4 {
            cpu.step(&mut bus);
        }

        assert_eq!(bus.read(0xC100), 0x42);
        assert_eq!(cpu.hl(), 0xC101);
        assert!(cpu.halted);
    }

    #[test]
    fn math_and_call_ret_work() {
        let mut bus = Bus::new();
        let mut cpu = Cpu::new();
        cpu.pc = 0xC000;

        let main_prog = [0x3E, 10, 0xCD, 0x10, 0xC0, 0x76];
        for (i, b) in main_prog.iter().enumerate() {
            bus.write(0xC000 + i as u16, *b);
        }
        bus.write(0xC010, 0xC6);
        bus.write(0xC011, 5);
        bus.write(0xC012, 0xC9);

        for _ in 0..5 {
            cpu.step(&mut bus);
        }

        assert_eq!(cpu.a, 15);
        assert!(cpu.halted);
    }

    #[test]
    fn cb_bit_and_swap_work() {
        let mut bus = Bus::new();
        let mut cpu = Cpu::new();
        cpu.pc = 0xC000;
        cpu.a = 0x12;

        // SWAP A (CB 37), then BIT 7, A (CB 7F)
        let prog = [0xCB, 0x37, 0xCB, 0x7F];
        for (i, b) in prog.iter().enumerate() {
            bus.write(0xC000 + i as u16, *b);
        }

        cpu.step(&mut bus);
        assert_eq!(cpu.a, 0x21);

        cpu.step(&mut bus);
        assert!(cpu.flag(FLAG_Z)); // Bit 7 of 0x21 is 0
    }

    #[test]
    fn vblank_interrupt_jumps_to_0040() {
        let mut bus = Bus::new();
        let mut cpu = Cpu::new();
        cpu.pc = 0xC000;
        cpu.ime = true;
        bus.ie = 0x01;       // Enable VBlank interrupt
        bus.io[0x0F] = 0x01; // Request VBlank interrupt

        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x0040);
        assert!(!cpu.ime);
        assert_eq!(bus.io[0x0F], 0x00);
    }
}

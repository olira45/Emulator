const CPU_HZ: f64 = 1_789_773.0;
const SAMPLE_RATE: f64 = 44_100.0;
const CYCLES_PER_SAMPLE: f64 = CPU_HZ / SAMPLE_RATE;

const LENGTH_TABLE: [u8; 32] = [
    10,254, 20,2, 40,4, 80,6, 160,8, 60,10, 14,12, 26,14,
    12,16, 24,18, 48,20, 96,22, 192,24, 72,26, 16,28, 32,30,
];
const DUTY: [[u8; 8]; 4] = [
    [0,1,0,0,0,0,0,0], [0,1,1,0,0,0,0,0], [0,1,1,1,1,0,0,0], [1,0,0,1,1,1,1,1],
];
const TRI_SEQ: [u8; 32] = [
    15,14,13,12,11,10,9,8,7,6,5,4,3,2,1,0, 0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,
];

#[derive(Default)]
struct Pulse {
    ch1: bool, enabled: bool, duty: usize, halt: bool, const_vol: bool,
    vol: u8, env_div: u8, env_val: u8, env_start: bool,
    sw_en: bool, sw_neg: bool, sw_shift: u8, sw_p: u8, sw_div: u8, sw_reload: bool,
    period: u16, timer: i32, step: usize, length: u8,
}

impl Pulse {
    fn write(&mut self, reg: usize, v: u8) {
        match reg {
            0 => { self.duty = (v >> 6) as usize; self.halt = (v & 0x20) != 0; self.const_vol = (v & 0x10) != 0; self.vol = v & 0x0F; }
            1 => { self.sw_en = (v & 0x80) != 0; self.sw_p = (v >> 4) & 7; self.sw_neg = (v & 0x08) != 0; self.sw_shift = v & 7; self.sw_reload = true; }
            2 => self.period = (self.period & 0x700) | (v as u16),
            _ => {
                self.period = (self.period & 0xFF) | (((v & 7) as u16) << 8);
                if self.enabled { self.length = LENGTH_TABLE[(v >> 3) as usize]; }
                self.step = 0; self.env_start = true;
            }
        }
    }
    fn step_env(&mut self) {
        if self.env_start { self.env_start = false; self.env_val = 15; self.env_div = self.vol; }
        else if self.env_div > 0 { self.env_div -= 1; }
        else { self.env_div = self.vol; if self.env_val > 0 { self.env_val -= 1; } else if self.halt { self.env_val = 15; } }
    }
    fn step_len(&mut self) { if !self.halt && self.length > 0 { self.length -= 1; } }
    fn sweep_target(&self) -> u16 {
        let d = self.period >> self.sw_shift;
        if self.sw_neg { self.period.saturating_sub(d + u16::from(self.ch1)) } else { self.period + d }
    }
    fn step_sweep(&mut self) {
        let target = self.sweep_target();
        if self.sw_div == 0 && self.sw_en && self.sw_shift > 0 && self.period >= 8 && target <= 0x7FF {
            self.period = target;
        }
        if self.sw_div == 0 || self.sw_reload { self.sw_div = self.sw_p; self.sw_reload = false; }
        else { self.sw_div -= 1; }
    }
    fn tick(&mut self, c: u32) {
        self.timer -= c as i32;
        while self.timer <= 0 { self.timer += ((self.period + 1) * 2).max(2) as i32; self.step = (self.step + 1) & 7; }
    }
    fn out(&self) -> u8 {
        if !self.enabled || self.length == 0 || self.period < 8 || self.sweep_target() > 0x7FF || DUTY[self.duty][self.step] == 0 { 0 }
        else if self.const_vol { self.vol } else { self.env_val }
    }
}

#[derive(Default)]
struct Triangle {
    enabled: bool, ctrl: bool, lin_load: u8, lin_reload: bool, lin: u8,
    length: u8, period: u16, timer: i32, step: usize,
}

impl Triangle {
    fn write(&mut self, reg: usize, v: u8) {
        match reg {
            0 => { self.ctrl = (v & 0x80) != 0; self.lin_load = v & 0x7F; }
            2 => self.period = (self.period & 0x700) | (v as u16),
            3 => {
                self.period = (self.period & 0xFF) | (((v & 7) as u16) << 8);
                if self.enabled { self.length = LENGTH_TABLE[(v >> 3) as usize]; }
                self.lin_reload = true;
            }
            _ => {}
        }
    }
    fn step_lin(&mut self) {
        if self.lin_reload { self.lin = self.lin_load; } else if self.lin > 0 { self.lin -= 1; }
        if !self.ctrl { self.lin_reload = false; }
    }
    fn step_len(&mut self) { if !self.ctrl && self.length > 0 { self.length -= 1; } }
    fn tick(&mut self, c: u32) {
        self.timer -= c as i32;
        while self.timer <= 0 {
            self.timer += (self.period + 1).max(1) as i32;
            if self.length > 0 && self.lin > 0 { self.step = (self.step + 1) & 31; }
        }
    }
    fn out(&self) -> u8 { if self.period < 2 { 7 } else { TRI_SEQ[self.step] } }
}

const NOISE_PERIOD: [u16; 16] = [4, 8, 16, 32, 64, 96, 128, 160, 202, 254, 380, 508, 762, 1016, 2034, 4068];

struct Noise {
    enabled: bool, halt: bool, const_vol: bool, vol: u8, env_div: u8, env_val: u8, env_start: bool,
    mode: bool, period: u16, timer: i32, lfsr: u16, length: u8,
}

impl Noise {
    fn new() -> Self {
        Self { enabled: false, halt: false, const_vol: false, vol: 0, env_div: 0, env_val: 0, env_start: false, mode: false, period: 4, timer: 4, lfsr: 1, length: 0 }
    }
    fn write(&mut self, reg: usize, v: u8) {
        match reg {
            0 => { self.halt = (v & 0x20) != 0; self.const_vol = (v & 0x10) != 0; self.vol = v & 0x0F; }
            2 => { self.mode = (v & 0x80) != 0; self.period = NOISE_PERIOD[(v & 0x0F) as usize]; }
            3 => { if self.enabled { self.length = LENGTH_TABLE[(v >> 3) as usize]; } self.env_start = true; }
            _ => {}
        }
    }
    fn step_env(&mut self) {
        if self.env_start { self.env_start = false; self.env_val = 15; self.env_div = self.vol; }
        else if self.env_div > 0 { self.env_div -= 1; }
        else { self.env_div = self.vol; if self.env_val > 0 { self.env_val -= 1; } else if self.halt { self.env_val = 15; } }
    }
    fn step_len(&mut self) { if !self.halt && self.length > 0 { self.length -= 1; } }
    fn tick(&mut self, c: u32) {
        self.timer -= c as i32;
        while self.timer <= 0 {
            self.timer += self.period.max(1) as i32;
            let fb = (self.lfsr & 1) ^ ((self.lfsr >> if self.mode { 6 } else { 1 }) & 1);
            self.lfsr = (self.lfsr >> 1) | (fb << 14);
        }
    }
    fn out(&self) -> u8 {
        if !self.enabled || self.length == 0 || (self.lfsr & 1) != 0 { 0 }
        else if self.const_vol { self.vol } else { self.env_val }
    }
}

pub struct Apu {
    p1: Pulse, p2: Pulse, tri: Triangle, noise: Noise,
    frame_cycles: u32, frame_step: u8, sample_accum: f64, samples: Vec<f32>,
}

impl Apu {
    pub fn new() -> Self {
        Self { p1: Pulse { ch1: true, ..Pulse::default() }, p2: Pulse::default(), tri: Triangle::default(), noise: Noise::new(), frame_cycles: 0, frame_step: 0, sample_accum: 0.0, samples: Vec::new() }
    }
    pub fn reset(&mut self) { *self = Self::new(); }

    pub fn read_status(&self) -> u8 {
        u8::from(self.p1.length > 0) | (u8::from(self.p2.length > 0) << 1) | (u8::from(self.tri.length > 0) << 2) | (u8::from(self.noise.length > 0) << 3)
    }

    pub fn write_reg(&mut self, addr: u16, v: u8) {
        match addr {
            0x4000..=0x4003 => self.p1.write((addr - 0x4000) as usize, v),
            0x4004..=0x4007 => self.p2.write((addr - 0x4004) as usize, v),
            0x4008..=0x400B => self.tri.write((addr - 0x4008) as usize, v),
            0x400C..=0x400F => self.noise.write((addr - 0x400C) as usize, v),
            0x4015 => {
                self.p1.enabled = (v & 1) != 0; if !self.p1.enabled { self.p1.length = 0; }
                self.p2.enabled = (v & 2) != 0; if !self.p2.enabled { self.p2.length = 0; }
                self.tri.enabled = (v & 4) != 0; if !self.tri.enabled { self.tri.length = 0; }
                self.noise.enabled = (v & 8) != 0; if !self.noise.enabled { self.noise.length = 0; }
            }
            0x4017 => if (v & 0x80) != 0 { self.clock_quarter(); self.clock_half(); },
            _ => {}
        }
    }

    fn clock_quarter(&mut self) { self.p1.step_env(); self.p2.step_env(); self.tri.step_lin(); self.noise.step_env(); }
    fn clock_half(&mut self) { self.p1.step_len(); self.p2.step_len(); self.tri.step_len(); self.noise.step_len(); self.p1.step_sweep(); self.p2.step_sweep(); }

    pub fn step(&mut self, cpu_cycles: u32) {
        self.p1.tick(cpu_cycles); self.p2.tick(cpu_cycles); self.tri.tick(cpu_cycles); self.noise.tick(cpu_cycles);
        self.frame_cycles += cpu_cycles;
        while self.frame_cycles >= 7457 {
            self.frame_cycles -= 7457;
            self.clock_quarter();
            if self.frame_step % 2 == 1 { self.clock_half(); }
            self.frame_step = (self.frame_step + 1) & 3;
        }
        self.sample_accum += cpu_cycles as f64;
        while self.sample_accum >= CYCLES_PER_SAMPLE {
            self.sample_accum -= CYCLES_PER_SAMPLE;
            let ps = (self.p1.out() + self.p2.out()) as f32;
            let po = if ps == 0.0 { 0.0 } else { 95.88 / ((8128.0 / ps) + 100.0) };
            let ts = (self.tri.out() as f32 / 8227.0) + (self.noise.out() as f32 / 12241.0);
            let to = if ts == 0.0 { 0.0 } else { 159.79 / ((1.0 / ts) + 100.0) };
            let s = (po + to - 0.15) * 0.7;
            self.samples.push(s); self.samples.push(s);
        }
    }

    pub fn drain_samples(&mut self, out: &mut Vec<f32>) { out.extend_from_slice(&self.samples); self.samples.clear(); }
}

impl Default for Apu { fn default() -> Self { Self::new() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nes_apu_generates_audio() {
        let mut apu = Apu::new();
        apu.write_reg(0x4015, 0x01);
        apu.write_reg(0x4000, 0xBF);
        apu.write_reg(0x4002, 0xAA);
        apu.write_reg(0x4003, 0x08);
        apu.step(29_780);
        let mut out = Vec::new();
        apu.drain_samples(&mut out);
        assert!(!out.is_empty());
        assert!(out.iter().any(|&s| s.abs() > 0.01));
    }
}

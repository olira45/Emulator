const CPU_HZ: f64 = 4_194_304.0;
const SAMPLE_RATE: f64 = 44_100.0;
const CYCLES_PER_SAMPLE: f64 = CPU_HZ / SAMPLE_RATE;

const DUTY_TABLE: [[u8; 8]; 4] = [
    [0, 0, 0, 0, 0, 0, 0, 1], // 12.5%
    [1, 0, 0, 0, 0, 0, 0, 1], // 25%
    [1, 0, 0, 0, 0, 1, 1, 1], // 50%
    [0, 1, 1, 1, 1, 1, 1, 0], // 75%
];

#[derive(Default)]
struct Envelope {
    initial: u8,
    add: bool,
    period: u8,
    volume: u8,
    timer: u8,
}

impl Envelope {
    fn write(&mut self, val: u8) {
        self.initial = val >> 4;
        self.add = (val & 0x08) != 0;
        self.period = val & 0x07;
    }

    fn trigger(&mut self) {
        self.volume = self.initial;
        self.timer = self.period;
    }

    fn step(&mut self) {
        if self.period == 0 {
            return;
        }
        if self.timer > 0 {
            self.timer -= 1;
        }
        if self.timer == 0 {
            self.timer = self.period;
            if self.add && self.volume < 15 {
                self.volume += 1;
            } else if !self.add && self.volume > 0 {
                self.volume -= 1;
            }
        }
    }
}

struct PulseChannel {
    has_sweep: bool,
    enabled: bool,
    dac_enabled: bool,
    duty: usize,
    duty_step: usize,
    length: u16,
    length_enabled: bool,
    freq: u16,
    timer: i32,
    env: Envelope,
    sweep_period: u8,
    sweep_negate: bool,
    sweep_shift: u8,
    sweep_timer: u8,
    sweep_shadow: u16,
    sweep_enabled: bool,
}

impl PulseChannel {
    fn new(has_sweep: bool) -> Self {
        Self {
            has_sweep,
            enabled: false,
            dac_enabled: false,
            duty: 0,
            duty_step: 0,
            length: 0,
            length_enabled: false,
            freq: 0,
            timer: 4,
            env: Envelope::default(),
            sweep_period: 0,
            sweep_negate: false,
            sweep_shift: 0,
            sweep_timer: 0,
            sweep_shadow: 0,
            sweep_enabled: false,
        }
    }

    fn write_reg(&mut self, idx: usize, val: u8) {
        match idx {
            0 if self.has_sweep => {
                self.sweep_period = (val >> 4) & 0x07;
                self.sweep_negate = (val & 0x08) != 0;
                self.sweep_shift = val & 0x07;
            }
            1 => {
                self.duty = (val >> 6) as usize;
                self.length = 64 - (val & 0x3F) as u16;
            }
            2 => {
                self.env.write(val);
                self.dac_enabled = (val & 0xF8) != 0;
                if !self.dac_enabled {
                    self.enabled = false;
                }
            }
            3 => self.freq = (self.freq & 0x0700) | (val as u16),
            4 => {
                self.freq = (self.freq & 0x00FF) | (((val & 0x07) as u16) << 8);
                self.length_enabled = (val & 0x40) != 0;
                if (val & 0x80) != 0 {
                    self.trigger();
                }
            }
            _ => {}
        }
    }

    fn trigger(&mut self) {
        self.enabled = self.dac_enabled;
        if self.length == 0 {
            self.length = 64;
        }
        self.timer = ((2048 - self.freq.min(2047)) * 4).max(4) as i32;
        self.env.trigger();
        if self.has_sweep {
            self.sweep_shadow = self.freq;
            self.sweep_timer = if self.sweep_period == 0 { 8 } else { self.sweep_period };
            self.sweep_enabled = self.sweep_period != 0 || self.sweep_shift != 0;
            if self.sweep_shift != 0 {
                let _ = self.calc_sweep();
            }
        }
    }

    fn calc_sweep(&mut self) -> u16 {
        let delta = self.sweep_shadow >> self.sweep_shift;
        let next = if self.sweep_negate {
            self.sweep_shadow.saturating_sub(delta)
        } else {
            self.sweep_shadow + delta
        };
        if next > 2047 {
            self.enabled = false;
        }
        next
    }

    fn step_sweep(&mut self) {
        if !self.has_sweep || !self.sweep_enabled {
            return;
        }
        if self.sweep_timer > 0 {
            self.sweep_timer -= 1;
        }
        if self.sweep_timer == 0 {
            self.sweep_timer = if self.sweep_period == 0 { 8 } else { self.sweep_period };
            if self.sweep_period != 0 {
                let next = self.calc_sweep();
                if next <= 2047 && self.sweep_shift != 0 {
                    self.freq = next;
                    self.sweep_shadow = next;
                    let _ = self.calc_sweep();
                }
            }
        }
    }

    fn step_length(&mut self) {
        if self.length_enabled && self.length > 0 {
            self.length -= 1;
            if self.length == 0 {
                self.enabled = false;
            }
        }
    }

    fn tick(&mut self, cycles: u32) {
        self.timer -= cycles as i32;
        while self.timer <= 0 {
            self.timer += ((2048 - self.freq.min(2047)) * 4).max(4) as i32;
            self.duty_step = (self.duty_step + 1) & 7;
        }
    }

    fn output(&self) -> f32 {
        if !self.enabled || !self.dac_enabled {
            return 0.0;
        }
        let bit = DUTY_TABLE[self.duty][self.duty_step];
        if bit == 1 {
            (self.env.volume as f32) / 15.0
        } else {
            -(self.env.volume as f32) / 15.0
        }
    }
}

#[derive(Default)]
struct WaveChannel {
    enabled: bool,
    dac_enabled: bool,
    length: u16,
    length_enabled: bool,
    volume_code: u8,
    freq: u16,
    timer: i32,
    pos: usize,
    wave_ram: [u8; 16],
}

impl WaveChannel {
    fn write_reg(&mut self, idx: usize, val: u8) {
        match idx {
            0 => {
                self.dac_enabled = (val & 0x80) != 0;
                if !self.dac_enabled {
                    self.enabled = false;
                }
            }
            1 => self.length = 256 - (val as u16),
            2 => self.volume_code = (val >> 5) & 0x03,
            3 => self.freq = (self.freq & 0x0700) | (val as u16),
            4 => {
                self.freq = (self.freq & 0x00FF) | (((val & 0x07) as u16) << 8);
                self.length_enabled = (val & 0x40) != 0;
                if (val & 0x80) != 0 {
                    self.enabled = self.dac_enabled;
                    if self.length == 0 {
                        self.length = 256;
                    }
                    self.pos = 0;
                    self.timer = ((2048 - self.freq.min(2047)) * 2).max(2) as i32;
                }
            }
            _ => {}
        }
    }

    fn step_length(&mut self) {
        if self.length_enabled && self.length > 0 {
            self.length -= 1;
            if self.length == 0 {
                self.enabled = false;
            }
        }
    }

    fn tick(&mut self, cycles: u32) {
        self.timer -= cycles as i32;
        while self.timer <= 0 {
            self.timer += ((2048 - self.freq.min(2047)) * 2).max(2) as i32;
            self.pos = (self.pos + 1) & 31;
        }
    }

    fn output(&self) -> f32 {
        if !self.enabled || !self.dac_enabled || self.volume_code == 0 {
            return 0.0;
        }
        let byte = self.wave_ram[self.pos / 2];
        let sample = if self.pos % 2 == 0 { byte >> 4 } else { byte & 0x0F };
        let shifted = match self.volume_code {
            1 => sample,
            2 => sample >> 1,
            3 => sample >> 2,
            _ => 0,
        };
        (shifted as f32 / 7.5) - 1.0
    }
}

struct NoiseChannel {
    enabled: bool,
    dac_enabled: bool,
    length: u16,
    length_enabled: bool,
    env: Envelope,
    nr43: u8,
    timer: i32,
    lfsr: u16,
}

impl NoiseChannel {
    fn new() -> Self {
        Self {
            enabled: false,
            dac_enabled: false,
            length: 0,
            length_enabled: false,
            env: Envelope::default(),
            nr43: 0,
            timer: 8,
            lfsr: 0x7FFF,
        }
    }

    fn period(&self) -> i32 {
        let base = [8u32, 16, 32, 48, 64, 80, 96, 112][(self.nr43 & 0x07) as usize];
        let shift = (self.nr43 >> 4) as u32;
        (base << shift).max(8) as i32
    }

    fn write_reg(&mut self, idx: usize, val: u8) {
        match idx {
            1 => self.length = 64 - (val & 0x3F) as u16,
            2 => {
                self.env.write(val);
                self.dac_enabled = (val & 0xF8) != 0;
                if !self.dac_enabled {
                    self.enabled = false;
                }
            }
            3 => self.nr43 = val,
            4 => {
                self.length_enabled = (val & 0x40) != 0;
                if (val & 0x80) != 0 {
                    self.enabled = self.dac_enabled;
                    if self.length == 0 {
                        self.length = 64;
                    }
                    self.lfsr = 0x7FFF;
                    self.timer = self.period();
                    self.env.trigger();
                }
            }
            _ => {}
        }
    }

    fn step_length(&mut self) {
        if self.length_enabled && self.length > 0 {
            self.length -= 1;
            if self.length == 0 {
                self.enabled = false;
            }
        }
    }

    fn tick(&mut self, cycles: u32) {
        self.timer -= cycles as i32;
        while self.timer <= 0 {
            self.timer += self.period();
            let xor = (self.lfsr & 1) ^ ((self.lfsr >> 1) & 1);
            self.lfsr = (self.lfsr >> 1) | (xor << 14);
            if (self.nr43 & 0x08) != 0 {
                self.lfsr = (self.lfsr & !(1 << 6)) | (xor << 6);
            }
        }
    }

    fn output(&self) -> f32 {
        if !self.enabled || !self.dac_enabled {
            return 0.0;
        }
        let v = (self.env.volume as f32) / 15.0;
        if (self.lfsr & 1) == 0 { v } else { -v }
    }
}

pub struct Apu {
    power: bool,
    regs: [u8; 0x20],
    ch1: PulseChannel,
    ch2: PulseChannel,
    ch3: WaveChannel,
    ch4: NoiseChannel,
    nr50: u8,
    nr51: u8,
    fs_cycles: u32,
    fs_step: u8,
    sample_accum: f64,
    samples: Vec<f32>,
}

impl Apu {
    pub fn new() -> Self {
        Self {
            power: true,
            regs: [0; 0x20],
            ch1: PulseChannel::new(true),
            ch2: PulseChannel::new(false),
            ch3: WaveChannel::default(),
            ch4: NoiseChannel::new(),
            nr50: 0x77,
            nr51: 0xF3,
            fs_cycles: 0,
            fs_step: 0,
            sample_accum: 0.0,
            samples: Vec::new(),
        }
    }

    pub fn reset(&mut self) {
        let mut fresh = Self::new();
        fresh.samples.clear();
        *self = fresh;
    }

    pub fn read_reg(&self, addr: u16) -> u8 {
        match addr {
            0xFF26 => {
                let mut status = if self.power { 0xF0 } else { 0x70 };
                if self.ch1.enabled { status |= 0x01; }
                if self.ch2.enabled { status |= 0x02; }
                if self.ch3.enabled { status |= 0x04; }
                if self.ch4.enabled { status |= 0x08; }
                status
            }
            0xFF30..=0xFF3F => self.ch3.wave_ram[(addr - 0xFF30) as usize],
            0xFF10..=0xFF25 => self.regs[(addr - 0xFF10) as usize],
            _ => 0xFF,
        }
    }

    pub fn write_reg(&mut self, addr: u16, val: u8) {
        if let 0xFF30..=0xFF3F = addr {
            self.ch3.wave_ram[(addr - 0xFF30) as usize] = val;
            return;
        }
        if addr == 0xFF26 {
            let was_on = self.power;
            self.power = (val & 0x80) != 0;
            if was_on && !self.power {
                self.regs.fill(0);
                self.ch1 = PulseChannel::new(true);
                self.ch2 = PulseChannel::new(false);
                let wave_backup = self.ch3.wave_ram;
                self.ch3 = WaveChannel { wave_ram: wave_backup, ..WaveChannel::default() };
                self.ch4 = NoiseChannel::new();
                self.nr50 = 0;
                self.nr51 = 0;
            }
            return;
        }
        if !self.power || !(0xFF10..=0xFF25).contains(&addr) {
            return;
        }

        self.regs[(addr - 0xFF10) as usize] = val;
        match addr {
            0xFF10..=0xFF14 => self.ch1.write_reg((addr - 0xFF10) as usize, val),
            0xFF16..=0xFF19 => self.ch2.write_reg((addr - 0xFF15) as usize, val),
            0xFF1A..=0xFF1E => self.ch3.write_reg((addr - 0xFF1A) as usize, val),
            0xFF20..=0xFF23 => self.ch4.write_reg((addr - 0xFF1F) as usize, val),
            0xFF24 => self.nr50 = val,
            0xFF25 => self.nr51 = val,
            _ => {}
        }
    }

    pub fn step(&mut self, cycles: u32) {
        if self.power {
            self.ch1.tick(cycles);
            self.ch2.tick(cycles);
            self.ch3.tick(cycles);
            self.ch4.tick(cycles);

            self.fs_cycles += cycles;
            while self.fs_cycles >= 8192 {
                self.fs_cycles -= 8192;
                if self.fs_step % 2 == 0 {
                    self.ch1.step_length();
                    self.ch2.step_length();
                    self.ch3.step_length();
                    self.ch4.step_length();
                }
                if self.fs_step == 2 || self.fs_step == 6 {
                    self.ch1.step_sweep();
                }
                if self.fs_step == 7 {
                    self.ch1.env.step();
                    self.ch2.env.step();
                    self.ch4.env.step();
                }
                self.fs_step = (self.fs_step + 1) & 7;
            }
        }

        self.sample_accum += cycles as f64;
        while self.sample_accum >= CYCLES_PER_SAMPLE {
            self.sample_accum -= CYCLES_PER_SAMPLE;
            let (l, r) = self.mix();
            self.samples.push(l);
            self.samples.push(r);
        }
    }

    pub fn drain_samples(&mut self, out: &mut Vec<f32>) {
        out.extend_from_slice(&self.samples);
        self.samples.clear();
    }

    fn mix(&self) -> (f32, f32) {
        if !self.power {
            return (0.0, 0.0);
        }
        let s = [self.ch1.output(), self.ch2.output(), self.ch3.output(), self.ch4.output()];
        let mut left = 0.0f32;
        let mut right = 0.0f32;
        for i in 0..4 {
            if (self.nr51 & (1 << (i + 4))) != 0 { left += s[i]; }
            if (self.nr51 & (1 << i)) != 0 { right += s[i]; }
        }
        let l_vol = (((self.nr50 >> 4) & 0x07) as f32 + 1.0) / 8.0;
        let r_vol = ((self.nr50 & 0x07) as f32 + 1.0) / 8.0;
        ((left * 0.25) * l_vol * 0.5, (right * 0.25) * r_vol * 0.5)
    }
}

impl Default for Apu {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pulse_channel_generates_audio() {
        let mut apu = Apu::new();
        apu.write_reg(0xFF26, 0x80); // Power ON
        apu.write_reg(0xFF24, 0x77); // Max volume
        apu.write_reg(0xFF25, 0xFF); // Both speakers
        apu.write_reg(0xFF11, 0x80); // 50% square wave
        apu.write_reg(0xFF12, 0xF0); // Full volume
        apu.write_reg(0xFF13, 0x00);
        apu.write_reg(0xFF14, 0x87); // Trigger note

        apu.step(70_224);
        let mut out = Vec::new();
        apu.drain_samples(&mut out);

        assert!(!out.is_empty());
        assert!(out.iter().any(|&s| s.abs() > 0.01));
    }

    #[test]
    fn nr52_power_off_mutes_channels() {
        let mut apu = Apu::new();
        apu.write_reg(0xFF12, 0xF0);
        apu.write_reg(0xFF14, 0x80);
        assert_eq!(apu.read_reg(0xFF26) & 0x01, 0x01);

        apu.write_reg(0xFF26, 0x00);
        assert_eq!(apu.read_reg(0xFF26) & 0x81, 0x00);
    }
}

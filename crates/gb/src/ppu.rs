use crate::bus::Bus;

pub const SCREEN_WIDTH: usize = 160;
pub const SCREEN_HEIGHT: usize = 144;

const DMG_PALETTE: [[u8; 4]; 4] = [
    [155, 188, 15, 255], // Shade 0: Lightest green
    [139, 172, 15, 255], // Shade 1: Light green
    [48, 98, 48, 255],   // Shade 2: Dark green
    [15, 56, 15, 255],   // Shade 3: Darkest green
];

pub struct Ppu {
    pub frame_buf: Vec<u8>,
    dot_cycles: u32,
    ly: u8,
    win_line: u8,
}

impl Ppu {
    pub fn new() -> Self {
        Self {
            frame_buf: vec![0; SCREEN_WIDTH * SCREEN_HEIGHT * 4],
            dot_cycles: 0,
            ly: 0,
            win_line: 0,
        }
    }

    pub fn reset(&mut self) {
        self.dot_cycles = 0;
        self.ly = 0;
        self.win_line = 0;
        self.frame_buf.fill(0);
    }

    /// Advance the PPU by `cycles` T-cycles. Returns `true` when a full frame finishes.
    pub fn step(&mut self, bus: &mut Bus, cycles: u32) -> bool {
        let lcdc = bus.io[0x40];
        if (lcdc & 0x80) == 0 {
            self.dot_cycles = 0;
            self.ly = 0;
            self.win_line = 0;
            bus.io[0x44] = 0;
            bus.io[0x41] &= 0xFC;
            return false;
        }

        let mut frame_done = false;
        self.dot_cycles += cycles;

        while self.dot_cycles >= 456 {
            self.dot_cycles -= 456;

            if (self.ly as usize) < SCREEN_HEIGHT {
                self.render_scanline(bus, self.ly as usize);
            }

            self.ly = (self.ly + 1) % 154;
            if self.ly == 0 {
                self.win_line = 0;
            }
            bus.io[0x44] = self.ly;

            if self.ly == 144 {
                bus.io[0x0F] |= 0x01; // Request VBlank interrupt
                frame_done = true;
            }
        }

        let mode = if self.ly >= 144 {
            1
        } else if self.dot_cycles < 80 {
            2
        } else if self.dot_cycles < 252 {
            3
        } else {
            0
        };
        let lyc_match = if self.ly == bus.io[0x45] { 0x04 } else { 0 };
        bus.io[0x41] = (bus.io[0x41] & 0xF8) | lyc_match | mode;

        frame_done
    }

    fn render_scanline(&mut self, bus: &Bus, y: usize) {
        let lcdc = bus.io[0x40];
        let bgp = bus.io[0x47];
        let scy = bus.io[0x42] as usize;
        let scx = bus.io[0x43] as usize;
        let wx = bus.io[0x4B] as usize;
        let wy = bus.io[0x4A] as usize;

        let bg_enabled = (lcdc & 0x01) != 0;
        let win_enabled = bg_enabled && (lcdc & 0x20) != 0 && y >= wy;
        let bg_map_base = if (lcdc & 0x08) != 0 { 0x1C00 } else { 0x1800 };
        let win_map_base = if (lcdc & 0x40) != 0 { 0x1C00 } else { 0x1800 };
        let unsigned_tiles = (lcdc & 0x10) != 0;

        let mut bg_color_ids = [0u8; SCREEN_WIDTH];
        let mut drew_window = false;

        for x in 0..SCREEN_WIDTH {
            let color_id = if bg_enabled {
                let use_win = win_enabled && (x + 7) >= wx;
                let (map_base, map_y, map_x, tile_row, tile_col) = if use_win {
                    drew_window = true;
                    let w_row = self.win_line as usize;
                    let w_col = x + 7 - wx;
                    (win_map_base, (w_row / 8) % 32, (w_col / 8) % 32, w_row % 8, w_col % 8)
                } else {
                    let sy = (y + scy) & 0xFF;
                    let sx = (x + scx) & 0xFF;
                    (bg_map_base, sy / 8, sx / 8, sy % 8, sx % 8)
                };

                let tile_id = bus.vram[map_base + map_y * 32 + map_x];
                let tile_addr = if unsigned_tiles {
                    (tile_id as usize) * 16
                } else {
                    (0x1000_isize + ((tile_id as i8) as isize) * 16) as usize
                };

                let lo = bus.vram[tile_addr + tile_row * 2];
                let hi = bus.vram[tile_addr + tile_row * 2 + 1];
                let bit = 7 - tile_col;
                (((hi >> bit) & 1) << 1) | ((lo >> bit) & 1)
            } else {
                0
            };

            bg_color_ids[x] = color_id;
            let shade = ((bgp >> (color_id * 2)) & 0x03) as usize;
            let idx = (y * SCREEN_WIDTH + x) * 4;
            self.frame_buf[idx..idx + 4].copy_from_slice(&DMG_PALETTE[shade]);
        }

        if drew_window {
            self.win_line = self.win_line.wrapping_add(1);
        }

        if (lcdc & 0x02) != 0 {
            self.render_sprites(bus, y, (lcdc & 0x04) != 0, &bg_color_ids);
        }
    }

    fn render_sprites(&mut self, bus: &Bus, y: usize, tall: bool, bg_color_ids: &[u8; SCREEN_WIDTH]) {
        let height: i32 = if tall { 16 } else { 8 };
        let y_i32 = y as i32;

        let mut visible = [0usize; 10];
        let mut count = 0usize;
        for i in 0..40 {
            let sy = (bus.oam[i * 4] as i32) - 16;
            if y_i32 >= sy && y_i32 < sy + height {
                visible[count] = i;
                count += 1;
                if count == 10 {
                    break;
                }
            }
        }

        visible[..count].sort_by_key(|&i| (bus.oam[i * 4 + 1], i));
        let mut sprite_drawn = [false; SCREEN_WIDTH];

        for &i in &visible[..count] {
            let sy = (bus.oam[i * 4] as i32) - 16;
            let sx = (bus.oam[i * 4 + 1] as i32) - 8;
            let mut tile_id = bus.oam[i * 4 + 2];
            let flags = bus.oam[i * 4 + 3];

            let mut row = (y_i32 - sy) as usize;
            if (flags & 0x40) != 0 {
                row = (height as usize - 1) - row;
            }
            if tall {
                tile_id &= 0xFE;
            }

            let tile_addr = (tile_id as usize) * 16 + row * 2;
            let lo = bus.vram[tile_addr];
            let hi = bus.vram[tile_addr + 1];
            let palette = if (flags & 0x10) != 0 { bus.io[0x49] } else { bus.io[0x48] };
            let behind_bg = (flags & 0x80) != 0;

            for col in 0..8usize {
                let px_i32 = sx + (col as i32);
                if px_i32 < 0 || px_i32 >= SCREEN_WIDTH as i32 {
                    continue;
                }
                let px = px_i32 as usize;
                if sprite_drawn[px] {
                    continue;
                }

                let bit = if (flags & 0x20) != 0 { col } else { 7 - col };
                let color_id = (((hi >> bit) & 1) << 1) | ((lo >> bit) & 1);
                if color_id == 0 {
                    continue;
                }

                sprite_drawn[px] = true;
                if behind_bg && bg_color_ids[px] != 0 {
                    continue;
                }

                let shade = ((palette >> (color_id * 2)) & 0x03) as usize;
                let idx = (y * SCREEN_WIDTH + px) * 4;
                self.frame_buf[idx..idx + 4].copy_from_slice(&DMG_PALETTE[shade]);
            }
        }
    }
}

impl Default for Ppu {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_background_tile_and_triggers_vblank() {
        let mut bus = Bus::new();
        let mut ppu = Ppu::new();

        bus.io[0x40] = 0x91;
        bus.io[0x47] = 0xE4;
        for i in 0..16 {
            bus.write(0x8010 + i, 0xFF);
        }
        bus.write(0x9800, 1);

        let mut frame_done = false;
        for _ in 0..154 {
            if ppu.step(&mut bus, 456) {
                frame_done = true;
            }
        }

        assert!(frame_done);
        assert_eq!(&ppu.frame_buf[0..4], &[15, 56, 15, 255]);
        assert_eq!(bus.io[0x0F] & 0x01, 0x01);
    }

    #[test]
    fn renders_sprite_over_background() {
        let mut bus = Bus::new();
        let mut ppu = Ppu::new();

        bus.io[0x40] = 0x93; // LCD on, BG on, Sprites on
        bus.io[0x47] = 0xE4;
        bus.io[0x48] = 0xE4;

        // Tile #2: all pixels color ID 2 (lo=0x00, hi=0xFF)
        for row in 0..8 {
            bus.write(0x8020 + row * 2, 0x00);
            bus.write(0x8020 + row * 2 + 1, 0xFF);
        }

        // OAM Sprite #0 at top-left (Y=16, X=8), tile #2
        bus.write(0xFE00, 16);
        bus.write(0xFE01, 8);
        bus.write(0xFE02, 2);
        bus.write(0xFE03, 0);

        for _ in 0..154 {
            ppu.step(&mut bus, 456);
        }

        assert_eq!(&ppu.frame_buf[0..4], &[48, 98, 48, 255]); // Dark green sprite pixel!
    }
}

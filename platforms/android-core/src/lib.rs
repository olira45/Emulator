use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use emu_common::{Button, Console, JoypadState};
use gb::GameBoy;
use jni::JNIEnv;
use jni::objects::{JByteArray, JClass, JFloatArray, JIntArray};
use jni::sys::{jboolean, jint};
use nes::Nes;
use snes::Snes;

enum Active { Gb(GameBoy), Nes(Nes), Snes(Snes) }
impl Active {
    fn as_console(&self) -> &dyn Console { match self { Self::Gb(g) => g, Self::Nes(n) => n, Self::Snes(s) => s } }
    fn as_console_mut(&mut self) -> &mut dyn Console { match self { Self::Gb(g) => g, Self::Nes(n) => n, Self::Snes(s) => s } }
}

struct AndroidEmu { active: Active, argb: Vec<i32>, audio: Vec<f32> }
impl AndroidEmu {
    fn new() -> Self { Self { active: Active::Gb(GameBoy::new()), argb: Vec::with_capacity(256 * 240), audio: Vec::with_capacity(4096) } }
}

static EMU: OnceLock<Mutex<AndroidEmu>> = OnceLock::new();
static BUTTON_MASK: AtomicU32 = AtomicU32::new(0);
fn emu() -> &'static Mutex<AndroidEmu> { EMU.get_or_init(|| Mutex::new(AndroidEmu::new())) }

fn mask_to_joypad(mask: u32) -> JoypadState {
    let mut pad = JoypadState::new();
    pad.set(Button::Right, (mask & 1) != 0); pad.set(Button::Left, (mask & 2) != 0);
    pad.set(Button::Up, (mask & 4) != 0); pad.set(Button::Down, (mask & 8) != 0);
    pad.set(Button::A, (mask & 16) != 0); pad.set(Button::B, (mask & 32) != 0);
    pad.set(Button::Select, (mask & 64) != 0); pad.set(Button::Start, (mask & 128) != 0); pad.set(Button::X, (mask & 256) != 0); pad.set(Button::Y, (mask & 512) != 0); pad.set(Button::L, (mask & 1024) != 0); pad.set(Button::R, (mask & 2048) != 0);
    pad
}

#[unsafe(no_mangle)] #[allow(non_snake_case)]
pub extern "system" fn Java_com_olira45_emulator_NativeBridge_screenWidth(_e: JNIEnv<'_>, _c: JClass<'_>) -> jint {
    emu().lock().unwrap().active.as_console().screen_width() as jint
}

#[unsafe(no_mangle)] #[allow(non_snake_case)]
pub extern "system" fn Java_com_olira45_emulator_NativeBridge_screenHeight(_e: JNIEnv<'_>, _c: JClass<'_>) -> jint {
    emu().lock().unwrap().active.as_console().screen_height() as jint
}

#[unsafe(no_mangle)] #[allow(non_snake_case)]
pub extern "system" fn Java_com_olira45_emulator_NativeBridge_loadRom(env: JNIEnv<'_>, _c: JClass<'_>, rom: JByteArray<'_>) -> jboolean {
    let Ok(bytes) = env.convert_byte_array(&rom) else { return 0; };
    let mut next = if bytes.starts_with(b"NES\x1a") { Active::Nes(Nes::new()) } else if bytes.len() >= 0x8000 && bytes.get(0x0104..0x0108) != Some(&[0xCE,0xED,0x66,0x66][..]) && bytes.get(0x0134..0x0138) != Some(b"DEMO".as_slice()) { Active::Snes(Snes::new()) } else { Active::Gb(GameBoy::new()) };
    if next.as_console_mut().load_rom(&bytes).is_ok() { emu().lock().unwrap().active = next; 1 } else { 0 }
}

#[unsafe(no_mangle)] #[allow(non_snake_case)]
pub extern "system" fn Java_com_olira45_emulator_NativeBridge_setButtons(_e: JNIEnv<'_>, _c: JClass<'_>, mask: jint) {
    BUTTON_MASK.store(mask as u32, Ordering::Relaxed);
}

#[unsafe(no_mangle)] #[allow(non_snake_case)]
pub extern "system" fn Java_com_olira45_emulator_NativeBridge_stepFrame(
    env: JNIEnv<'_>, _c: JClass<'_>, pixels_out: JIntArray<'_>, audio_out: JFloatArray<'_>,
) -> jint {
    let mut state = emu().lock().unwrap();
    let pad = mask_to_joypad(BUTTON_MASK.load(Ordering::Relaxed));
    let s = &mut *state;
    s.active.as_console_mut().set_input(0, pad);
    s.active.as_console_mut().step_frame();
    s.argb.clear();
    for px in s.active.as_console().frame_buffer().chunks_exact(4) {
        s.argb.push(((px[3] as i32) << 24) | ((px[0] as i32) << 16) | ((px[1] as i32) << 8) | (px[2] as i32));
    }
    let _ = env.set_int_array_region(&pixels_out, 0, &s.argb);
    s.audio.clear();
    s.active.as_console_mut().drain_audio_samples(&mut s.audio);
    let max_len = env.get_array_length(&audio_out).unwrap_or(0).max(0) as usize;
    let count = s.audio.len().min(max_len);
    let _ = env.set_float_array_region(&audio_out, 0, &s.audio[..count]);
    count as jint
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maps_buttons_to_joypad() {
        let pad = mask_to_joypad((1 << 4) | (1 << 7));
        assert!(pad.is_pressed(Button::A)); assert!(pad.is_pressed(Button::Start));
    }
}

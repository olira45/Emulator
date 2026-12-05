use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use emu_common::{Button, Console, JoypadState};
use gb::GameBoy;
use jni::JNIEnv;
use jni::objects::{JByteArray, JClass, JFloatArray, JIntArray};
use jni::sys::{jboolean, jint};

struct AndroidEmu {
    gb: GameBoy,
    argb: Vec<i32>,
    audio: Vec<f32>,
}

impl AndroidEmu {
    fn new() -> Self {
        Self {
            gb: GameBoy::new(),
            argb: Vec::with_capacity(160 * 144),
            audio: Vec::with_capacity(4096),
        }
    }
}

static EMU: OnceLock<Mutex<AndroidEmu>> = OnceLock::new();
static BUTTON_MASK: AtomicU32 = AtomicU32::new(0);

fn emu() -> &'static Mutex<AndroidEmu> {
    EMU.get_or_init(|| Mutex::new(AndroidEmu::new()))
}

fn mask_to_joypad(mask: u32) -> JoypadState {
    let mut pad = JoypadState::new();
    pad.set(Button::Right, (mask & (1 << 0)) != 0);
    pad.set(Button::Left, (mask & (1 << 1)) != 0);
    pad.set(Button::Up, (mask & (1 << 2)) != 0);
    pad.set(Button::Down, (mask & (1 << 3)) != 0);
    pad.set(Button::A, (mask & (1 << 4)) != 0);
    pad.set(Button::B, (mask & (1 << 5)) != 0);
    pad.set(Button::Select, (mask & (1 << 6)) != 0);
    pad.set(Button::Start, (mask & (1 << 7)) != 0);
    pad
}

#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub extern "system" fn Java_com_olira45_emulator_NativeBridge_screenWidth(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jint {
    emu().lock().unwrap().gb.screen_width() as jint
}

#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub extern "system" fn Java_com_olira45_emulator_NativeBridge_screenHeight(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jint {
    emu().lock().unwrap().gb.screen_height() as jint
}

#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub extern "system" fn Java_com_olira45_emulator_NativeBridge_loadRom(
    env: JNIEnv<'_>,
    _class: JClass<'_>,
    rom: JByteArray<'_>,
) -> jboolean {
    let Ok(bytes) = env.convert_byte_array(&rom) else {
        return 0;
    };
    let mut state = emu().lock().unwrap();
    u8::from(state.gb.load_rom(&bytes).is_ok())
}

#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub extern "system" fn Java_com_olira45_emulator_NativeBridge_setButtons(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    mask: jint,
) {
    BUTTON_MASK.store(mask as u32, Ordering::Relaxed);
}

#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub extern "system" fn Java_com_olira45_emulator_NativeBridge_stepFrame(
    env: JNIEnv<'_>,
    _class: JClass<'_>,
    pixels_out: JIntArray<'_>,
    audio_out: JFloatArray<'_>,
) -> jint {
    let mut state = emu().lock().unwrap();
    let pad = mask_to_joypad(BUTTON_MASK.load(Ordering::Relaxed));
    state.gb.set_input(0, pad);
    state.gb.step_frame();

    let state_ref = &mut *state;
    state_ref.argb.clear();
    for px in state_ref.gb.frame_buffer().chunks_exact(4) {
        let argb = ((px[3] as i32) << 24)
            | ((px[0] as i32) << 16)
            | ((px[1] as i32) << 8)
            | (px[2] as i32);
        state_ref.argb.push(argb);
    }
    let _ = env.set_int_array_region(&pixels_out, 0, &state_ref.argb);

    state_ref.audio.clear();
    state_ref.gb.drain_audio_samples(&mut state_ref.audio);
    let max_len = env.get_array_length(&audio_out).unwrap_or(0).max(0) as usize;
    let count = state_ref.audio.len().min(max_len);
    let _ = env.set_float_array_region(&audio_out, 0, &state_ref.audio[..count]);

    count as jint
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_buttons_to_joypad() {
        let pad = mask_to_joypad((1 << 4) | (1 << 7));
        assert!(pad.is_pressed(Button::A));
        assert!(pad.is_pressed(Button::Start));
        assert!(!pad.is_pressed(Button::B));
    }
}

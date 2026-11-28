use std::collections::{HashMap, HashSet};

use parking_lot::Mutex;

pub const FRAME_SWAP_RED_BLUE: u32 = 1;
pub const FRAME_FORCE: u32 = 2;
pub const FRAME_FLIP_Y: u32 = 4;

#[derive(Default)]
struct FrameSlot {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
    serial: u64,
    consumed: u64,
}

static FRAMES: Mutex<Option<HashMap<u32, FrameSlot>>> = Mutex::new(None);
static CLOSED: Mutex<Option<HashSet<u32>>> = Mutex::new(None);

pub fn store(id: u32, source: &[u8], width: usize, height: usize, row_stride: usize, pixel_stride: usize) {
    if width == 0 || height == 0 || pixel_stride != 4 || row_stride < width * 4 {
        return;
    }

    let Some(required) = row_stride
        .checked_mul(height - 1)
        .and_then(|offset| offset.checked_add(width * 4))
    else {
        return;
    };

    if source.len() < required {
        return;
    }

    if CLOSED.lock().as_ref().is_some_and(|closed| closed.contains(&id)) {
        return;
    }

    let mut frames = FRAMES.lock();
    let slot = frames.get_or_insert_with(HashMap::new).entry(id).or_default();

    let tight = width * 4;
    slot.pixels.resize(tight * height, 0);

    if row_stride == tight {
        slot.pixels.copy_from_slice(&source[..tight * height]);
    } else {
        for (row, chunk) in slot.pixels.chunks_exact_mut(tight).enumerate() {
            let start = row * row_stride;
            chunk.copy_from_slice(&source[start..start + tight]);
        }
    }

    slot.width = width;
    slot.height = height;
    slot.serial = slot.serial.wrapping_add(1);
}

pub fn copy_into(id: u32, dst: &mut [u8], dst_stride: usize, width: usize, height: usize, flags: u32) -> bool {
    let mut frames = FRAMES.lock();
    let Some(slot) = frames.as_mut().and_then(|frames| frames.get_mut(&id)) else {
        return false;
    };

    if slot.width != width || slot.height != height || slot.pixels.is_empty() {
        return false;
    }

    if slot.serial == slot.consumed && flags & FRAME_FORCE == 0 {
        return false;
    }

    let tight = width * 4;
    if dst_stride < tight || dst.len() < dst_stride * (height - 1) + tight {
        return false;
    }

    for (row, chunk) in slot.pixels.chunks_exact(tight).enumerate() {
        let target_row = if flags & FRAME_FLIP_Y != 0 {
            height - 1 - row
        } else {
            row
        };
        let start = target_row * dst_stride;
        let target = &mut dst[start..start + tight];

        if flags & FRAME_SWAP_RED_BLUE != 0 {
            let (pixels_out, _) = target.as_chunks_mut::<4>();
            let (pixels_in, _) = chunk.as_chunks::<4>();

            for (out, pixel) in pixels_out.iter_mut().zip(pixels_in) {
                out[0] = pixel[2];
                out[1] = pixel[1];
                out[2] = pixel[0];
                out[3] = pixel[3];
            }
        } else {
            target.copy_from_slice(chunk);
        }
    }

    slot.consumed = slot.serial;
    true
}

pub fn invalidate_all() {
    if let Some(frames) = FRAMES.lock().as_mut() {
        for slot in frames.values_mut() {
            slot.consumed = slot.serial.wrapping_sub(1);
        }
    }
}

pub fn open(id: u32) {
    if let Some(closed) = CLOSED.lock().as_mut() {
        closed.remove(&id);
    }

    if let Some(frames) = FRAMES.lock().as_mut() {
        frames.remove(&id);
    }
}

pub fn remove(id: u32) {
    CLOSED.lock().get_or_insert_with(HashSet::new).insert(id);

    if let Some(frames) = FRAMES.lock().as_mut() {
        frames.remove(&id);
    }
}

pub fn clear() {
    FRAMES.lock().take();
    CLOSED.lock().take();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_copied_once_unless_forced() {
        let source = vec![1u8, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0, 0];
        store(7, &source, 2, 1, 12, 4);

        let mut dst = vec![0u8; 8];
        assert!(copy_into(7, &mut dst, 8, 2, 1, FRAME_SWAP_RED_BLUE));
        assert_eq!(dst, vec![3, 2, 1, 4, 7, 6, 5, 8]);
        assert!(!copy_into(7, &mut dst, 8, 2, 1, 0));
        assert!(copy_into(7, &mut dst, 8, 2, 1, FRAME_FORCE));
        remove(7);

        store(7, &source, 2, 1, 12, 4);
        assert!(!copy_into(7, &mut dst, 8, 2, 1, FRAME_FORCE));

        open(7);
        store(7, &source, 2, 1, 12, 4);
        assert!(copy_into(7, &mut dst, 8, 2, 1, 0));
        remove(7);
    }
}

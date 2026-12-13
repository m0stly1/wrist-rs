// AndroidX Health Services 1.1.0, passive service registration only.
// No heap or recursion. All submessages borrow the original Binder payload.
const FACE: &[u8] = b"dev.watch8.surface";
const PROBE: &[u8] = b"dev.watch8.healthcheck";
const SERVICE: &[u8] = b"dev.watch8.surface.HeartRateService";
const HEART: &[u8] = b"\x0a\x0f\x0a\x09HeartRate\x10\x02\x18\x01";
const STEPS: &[u8] = b"\x0a\x11\x0a\x0bDaily Steps\x10\x01\x18\x02";

fn request(probe: bool, mode: i32, buf: &mut [u8]) -> usize {
    let package = if probe { PROBE } else { FACE };
    let mut n = 0;
    let mut put = |bytes: &[u8]| {
        buf[n..n + bytes.len()].copy_from_slice(bytes);
        n += bytes.len();
    };
    put(&[10, package.len() as u8]);
    put(package);
    if mode != 0 {
        put(&[18, SERVICE.len() as u8]);
        put(SERVICE);
        let steps = if mode == 2 { STEPS } else { &[] };
        put(&[26, (HEART.len() + steps.len() + 2) as u8]);
        put(HEART);
        put(steps);
        put(&[16, 0]);
    }
    n
}

fn varint(bytes: &mut &[u8]) -> Option<u64> {
    let mut n = 0;
    for shift in (0..64).step_by(7) {
        let (&x, rest) = bytes.split_first()?;
        *bytes = rest;
        if shift == 63 && x > 1 {
            return None;
        }
        n |= ((x & 127) as u64) << shift;
        if x < 128 {
            return Some(n);
        }
    }
    None
}

fn field<'a>(bytes: &mut &'a [u8]) -> Option<(u32, &'a [u8])> {
    let key = u32::try_from(varint(bytes)?).ok()?;
    if key < 8 {
        return None;
    }
    let len = match key & 7 {
        0 => {
            let len = bytes.len();
            let mut tmp = *bytes;
            varint(&mut tmp)?;
            len - tmp.len()
        }
        1 => 8,
        2 => usize::try_from(varint(bytes)?).ok()?,
        5 => 4,
        _ => return None,
    };
    let (data, rest) = bytes.split_at_checked(len)?;
    *bytes = rest;
    Some((key, data))
}

fn get(mut bytes: &[u8], key: u32) -> Option<&[u8]> {
    let mut result = None;
    while !bytes.is_empty() {
        let (tag, data) = field(&mut bytes)?;
        if tag == key {
            result = Some(data);
        }
    }
    result
}
fn number(bytes: &[u8], key: u32) -> Option<i64> {
    i64::try_from(varint(&mut get(bytes, key)?)?).ok()
}

// Output is [pulse time since boot, BPM, step time since boot, daily steps].
fn decode(mut event: &[u8], uptime: i64) -> Option<[i64; 4]> {
    let mut result = [0, 0, 0, -1];
    while !event.is_empty() {
        let (tag, response) = field(&mut event)?;
        if tag == 34 {
            return Some([-1, 0, 0, -1]);
        }
        if tag != 10 {
            continue;
        }
        let mut update = get(response, 10)?;
        while !update.is_empty() {
            let (tag, p) = field(&mut update)?;
            if tag != 10 {
                continue;
            }
            let ty = get(p, 10)?;
            let name = get(ty, 10)?;
            if name.iter().eq(b"HeartRate".iter()) {
                let t = number(p, 24)?;
                let bpm = f64::from_le_bytes(get(get(p, 18)?, 25)?.try_into().ok()?);
                if t > result[0] && t <= uptime && (0.5..=300.0).contains(&bpm) {
                    result[0] = t;
                    result[1] = (bpm + 0.5) as i64;
                }
            } else if name.iter().eq(b"Daily Steps".iter()) {
                let t = number(p, 32)?;
                let count = number(get(p, 18)?, 16)?;
                if t > result[2] && t <= uptime && count <= i32::MAX as i64 {
                    result[2] = t;
                    result[3] = count;
                }
            }
        }
    }
    Some(result)
}

#[cfg(not(test))]
mod jni {
    use super::*;
    type Env = *const *const usize;
    // JNI 1.6 table entries, android/ndk jni.h. No references outlive a call.
    macro_rules! function {
        ($env:ident,$index:expr,$ty:ty) => {
            core::mem::transmute::<usize, $ty>(*(*$env).add($index))
        };
    }
    #[no_mangle]
    pub unsafe extern "system" fn Java_dev_watch8_surface_HeartRateService_request(
        env: Env,
        _: usize,
        probe: u8,
        mode: i32,
    ) -> usize {
        let mut bytes = [0; 128];
        let n = request(probe != 0, mode, &mut bytes) as i32;
        let new = function!(env, 176, unsafe extern "system" fn(Env, i32) -> usize);
        let set = function!(
            env,
            208,
            unsafe extern "system" fn(Env, usize, i32, i32, *const u8)
        );
        let out = new(env, n);
        if out != 0 {
            set(env, out, 0, n, bytes.as_ptr());
        }
        out
    }
    #[no_mangle]
    pub unsafe extern "system" fn Java_dev_watch8_surface_HeartRateService_parse(
        env: Env,
        _: usize,
        input: usize,
        uptime: i64,
        out: usize,
    ) -> u8 {
        let len = function!(env, 171, unsafe extern "system" fn(Env, usize) -> i32);
        let acquire = function!(
            env,
            184,
            unsafe extern "system" fn(Env, usize, usize) -> *const u8
        );
        let release = function!(
            env,
            192,
            unsafe extern "system" fn(Env, usize, *const u8, i32)
        );
        let set = function!(
            env,
            212,
            unsafe extern "system" fn(Env, usize, i32, i32, *const i64)
        );
        if input == 0 || out == 0 || len(env, out) < 4 {
            return 0;
        }
        let n = len(env, input);
        if !(1..=1048576).contains(&n) {
            return 0;
        }
        let ptr = acquire(env, input, 0);
        if ptr.is_null() {
            return 0;
        }
        let result = decode(core::slice::from_raw_parts(ptr, n as usize), uptime);
        release(env, input, ptr, 2);
        if let Some(values) = result {
            set(env, out, 0, 4, values.as_ptr());
            1
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Independent AndroidX 1.1.0 generated protobuf fixtures with synthetic data.
    const REG:&[u8]=b"\x0a\x12\x64\x65\x76\x2e\x77\x61\x74\x63\x68\x38\x2e\x73\x75\x72\x66\x61\x63\x65\x12\x23\x64\x65\x76\x2e\x77\x61\x74\x63\x68\x38\x2e\x73\x75\x72\x66\x61\x63\x65\x2e\x48\x65\x61\x72\x74\x52\x61\x74\x65\x53\x65\x72\x76\x69\x63\x65\x1a\x26\x0a\x0f\x0a\x09\x48\x65\x61\x72\x74\x52\x61\x74\x65\x10\x02\x18\x01\x0a\x11\x0a\x0b\x44\x61\x69\x6c\x79\x20\x53\x74\x65\x70\x73\x10\x01\x18\x02\x10\x00";
    const EVENT:&[u8]=b"\x0a\x45\x0a\x43\x0a\x22\x0a\x0f\x0a\x09\x48\x65\x61\x72\x74\x52\x61\x74\x65\x10\x02\x18\x01\x12\x09\x19\x00\x00\x00\x00\x00\x20\x52\x40\x18\xdc\x0b\x20\xdc\x0b\x0a\x1d\x0a\x11\x0a\x0b\x44\x61\x69\x6c\x79\x20\x53\x74\x65\x70\x73\x10\x01\x18\x02\x12\x03\x10\x94\x4d\x18\x64\x20\xa4\x0d";
    #[test]
    fn registration_matches_androidx() {
        let mut buf = [0; 128];
        let n = request(false, 2, &mut buf);
        assert_eq!(&buf[..n], REG);
        let n = request(true, 1, &mut buf);
        assert_eq!(get(&buf[..n], 10), Some(PROBE));
        assert_eq!(get(get(&buf[..n], 26).unwrap(), 10), Some(&HEART[2..]));
        let n = request(false, 0, &mut buf);
        assert_eq!(&buf[..n], &REG[..20]);
    }
    #[test]
    fn mixed_androidx_batch_and_future_samples() {
        assert_eq!(decode(EVENT, 1800), Some([1500, 73, 1700, 9876]));
        assert_eq!(decode(EVENT, 1600), Some([1500, 73, 0, -1]));
        assert_eq!(decode(EVENT, 1400), Some([0, 0, 0, -1]));
        assert_eq!(decode(&[34, 0], 2000), Some([-1, 0, 0, -1]));
    }
    #[test]
    fn truncated_or_invalid_messages() {
        for n in 1..EVENT.len() {
            assert_eq!(decode(&EVENT[..n], 2000), None);
        }
        for bad in [&[255u8; 11][..], &[10, 255, 255, 255, 255, 15], &[0], &[11]] {
            assert_eq!(decode(bad, 2000), None);
        }
    }
}

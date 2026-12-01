/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `libkern/OSAtomic.h`
//!
//! Atomic operations.
//!
//! Right now touchHLE is a single host thread application.
//! Thus, the execution of host functions couldn't be interrupted
//! by other threads. So we consider host functions to be atomic!

use crate::dyld::FunctionExports;
use crate::export_c_func;
use crate::mem::{MutPtr, MutVoidPtr};
use crate::Environment;

fn OSAtomicAdd32(env: &mut Environment, amount: i32, value_ptr: MutPtr<i32>) -> i32 {
    OSAtomicAdd32Barrier(env, amount, value_ptr)
}

fn OSAtomicAdd32Barrier(env: &mut Environment, the_amount: i32, the_value: MutPtr<i32>) -> i32 {
    let curr = env.mem.read(the_value);
    let new = curr + the_amount;
    env.mem.write(the_value, new);
    new
}

fn OSAtomicCompareAndSwap32(
    env: &mut Environment,
    old_value: i32,
    new_value: i32,
    the_value: MutPtr<i32>,
) -> bool {
    OSAtomicCompareAndSwap32Barrier(env, old_value, new_value, the_value)
}

fn OSAtomicCompareAndSwapIntBarrier(
    env: &mut Environment,
    old_value: i32,
    new_value: i32,
    the_value: MutPtr<i32>,
) -> bool {
    OSAtomicCompareAndSwap32Barrier(env, old_value, new_value, the_value)
}

fn OSAtomicCompareAndSwap32Barrier(
    env: &mut Environment,
    old_value: i32,
    new_value: i32,
    the_value: MutPtr<i32>,
) -> bool {
    if old_value == env.mem.read(the_value) {
        env.mem.write(the_value, new_value);
        true
    } else {
        false
    }
}

fn OSAtomicCompareAndSwapPtr(
    env: &mut Environment,
    old_value: MutVoidPtr,
    new_value: MutVoidPtr,
    the_value: MutPtr<MutVoidPtr>,
) -> bool {
    OSAtomicCompareAndSwapPtrBarrier(env, old_value, new_value, the_value)
}

fn OSAtomicCompareAndSwapPtrBarrier(
    env: &mut Environment,
    old_value: MutVoidPtr,
    new_value: MutVoidPtr,
    the_value: MutPtr<MutVoidPtr>,
) -> bool {
    if old_value == env.mem.read(the_value) {
        env.mem.write(the_value, new_value);
        true
    } else {
        false
    }
}

fn OSMemoryBarrier(_env: &mut Environment) {
    // no-op
}

fn OSAtomicOr32(env: &mut Environment, mask: u32, the_value: MutPtr<u32>) -> u32 {
    OSAtomicOr32Barrier(env, mask, the_value)
}

fn OSAtomicOr32Barrier(env: &mut Environment, mask: u32, the_value: MutPtr<u32>) -> u32 {
    let new = env.mem.read(the_value) | mask;
    env.mem.write(the_value, new);
    new
}

fn OSAtomicAnd32(env: &mut Environment, mask: u32, the_value: MutPtr<u32>) -> u32 {
    OSAtomicAnd32Barrier(env, mask, the_value)
}

fn OSAtomicAnd32Barrier(env: &mut Environment, mask: u32, the_value: MutPtr<u32>) -> u32 {
    let new = env.mem.read(the_value) & mask;
    env.mem.write(the_value, new);
    new
}

/// Sets bit `n` (counting from the most significant bit of the first
/// byte, as Apple's are) to `set`, returning its old value.
fn test_and(env: &mut Environment, n: u32, the_address: MutVoidPtr, set: bool) -> bool {
    let byte_ptr = the_address.cast::<u8>() + (n >> 3);
    let mask = 0x80u8 >> (n & 7);
    let byte = env.mem.read(byte_ptr);
    let new = if set { byte | mask } else { byte & !mask };
    env.mem.write(byte_ptr, new);
    byte & mask != 0
}

fn OSAtomicTestAndSet(env: &mut Environment, n: u32, the_address: MutVoidPtr) -> bool {
    test_and(env, n, the_address, true)
}

fn OSAtomicTestAndSetBarrier(env: &mut Environment, n: u32, the_address: MutVoidPtr) -> bool {
    test_and(env, n, the_address, true)
}

fn OSAtomicTestAndClear(env: &mut Environment, n: u32, the_address: MutVoidPtr) -> bool {
    test_and(env, n, the_address, false)
}

fn OSAtomicTestAndClearBarrier(env: &mut Environment, n: u32, the_address: MutVoidPtr) -> bool {
    test_and(env, n, the_address, false)
}

/// `OSSpinLock`: 0 when free.
fn OSSpinLockTry(env: &mut Environment, lock: MutPtr<i32>) -> bool {
    if env.mem.read(lock) != 0 {
        return false;
    }
    env.mem.write(lock, 1);
    true
}

fn OSSpinLockLock(env: &mut Environment, lock: MutPtr<i32>) {
    // Another thread holds it: let it run until it lets go.
    while !OSSpinLockTry(env, lock) {
        env.yield_thread(crate::environment::ThreadBlock::NotBlocked);
    }
}

fn OSSpinLockUnlock(env: &mut Environment, lock: MutPtr<i32>) {
    env.mem.write(lock, 0);
}

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(OSAtomicAdd32(_, _)),
    export_c_func!(OSAtomicAdd32Barrier(_, _)),
    export_c_func!(OSAtomicCompareAndSwap32(_, _, _)),
    export_c_func!(OSAtomicCompareAndSwapIntBarrier(_, _, _)),
    export_c_func!(OSAtomicCompareAndSwap32Barrier(_, _, _)),
    export_c_func!(OSAtomicCompareAndSwapPtr(_, _, _)),
    export_c_func!(OSAtomicCompareAndSwapPtrBarrier(_, _, _)),
    export_c_func!(OSMemoryBarrier()),
    export_c_func!(OSAtomicOr32(_, _)),
    export_c_func!(OSAtomicOr32Barrier(_, _)),
    export_c_func!(OSAtomicAnd32(_, _)),
    export_c_func!(OSAtomicAnd32Barrier(_, _)),
    export_c_func!(OSAtomicTestAndSet(_, _)),
    export_c_func!(OSAtomicTestAndSetBarrier(_, _)),
    export_c_func!(OSAtomicTestAndClear(_, _)),
    export_c_func!(OSAtomicTestAndClearBarrier(_, _)),
    export_c_func!(OSSpinLockTry(_)),
    export_c_func!(OSSpinLockLock(_)),
    export_c_func!(OSSpinLockUnlock(_)),
];

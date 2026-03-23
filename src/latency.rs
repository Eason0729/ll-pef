use libc::{MAP_ANONYMOUS, MAP_PRIVATE, PROT_READ, PROT_WRITE, mmap, munmap};

const NULL: *mut std::ffi::c_void = std::ptr::null_mut();
const PAGE_SIZE: usize = 4096;

#[cfg(target_arch = "x86_64")]
mod intrinsics {
    use std::arch::x86_64::_mm_clflush;
    use std::arch::x86_64::_rdtsc;

    #[inline]
    pub fn rdtsc() -> u64 {
        unsafe { _rdtsc() }
    }

    #[inline]
    pub fn flush_cache_line(ptr: *const u8) {
        unsafe { _mm_clflush(ptr) };
    }
}

#[cfg(target_arch = "aarch64")]
mod intrinsics {
    #[inline]
    pub fn rdtsc() -> u64 {
        let val: u64;
        unsafe {
            core::arch::asm!(
                "mrs x0, cntvct_el0",
                out("x0") val
            );
        }
        val
    }

    #[inline]
    pub fn flush_cache_line(ptr: *const u8) {
        unsafe {
            core::arch::asm!(
                "dc civac, x0",
                in("x0") ptr as u64
            );
        }
    }
}

pub fn measure_l1i_latency() -> u64 {
    let mut code: Vec<u8> = Vec::with_capacity(4096);
    for _ in 0..1024 {
        code.push(0x90);
    }
    let exec_ptr = code.as_ptr();

    let warm_cycles = unsafe {
        let start = intrinsics::rdtsc();
        for _ in 0..1000 {
            core::hint::black_box(std::ptr::read_volatile(exec_ptr));
        }
        intrinsics::rdtsc() - start
    } / 1000;

    let cold_cycles = unsafe {
        intrinsics::flush_cache_line(exec_ptr);
        let start = intrinsics::rdtsc();
        core::hint::black_box(std::ptr::read_volatile(exec_ptr));
        intrinsics::rdtsc() - start
    };

    cold_cycles.saturating_sub(warm_cycles).max(1)
}

pub fn measure_l1d_latency() -> u64 {
    let ptr = unsafe {
        mmap(
            NULL,
            PAGE_SIZE,
            PROT_READ | PROT_WRITE,
            MAP_ANONYMOUS | MAP_PRIVATE,
            -1,
            0,
        )
    } as *mut u64;

    unsafe {
        std::ptr::write(ptr, 42u64);
    }

    let warm_cycles = unsafe {
        let start = intrinsics::rdtsc();
        for _ in 0..1000 {
            core::hint::black_box(std::ptr::read(ptr));
        }
        intrinsics::rdtsc() - start
    } / 1000;

    let cold_cycles = unsafe {
        intrinsics::flush_cache_line(ptr as *const u8);
        let start = intrinsics::rdtsc();
        core::hint::black_box(std::ptr::read(ptr));
        intrinsics::rdtsc() - start
    };

    unsafe { munmap(ptr as *mut libc::c_void, PAGE_SIZE) };

    cold_cycles.saturating_sub(warm_cycles).max(1)
}

pub fn measure_ll_latency() -> u64 {
    let size = 1024 * 1024;
    let ptr = unsafe {
        mmap(
            NULL,
            size,
            PROT_READ | PROT_WRITE,
            MAP_ANONYMOUS | MAP_PRIVATE,
            -1,
            0,
        )
    } as *mut u64;

    let stride = 64;

    for i in (0..size / 8).step_by(stride) {
        unsafe {
            std::ptr::write(ptr.add(i), i as u64);
        }
    }

    let warm_total: u64 = unsafe {
        let start = intrinsics::rdtsc();
        for _ in 0..10 {
            for i in (0..size / 8).step_by(stride) {
                core::hint::black_box(std::ptr::read(ptr.add(i)));
            }
        }
        intrinsics::rdtsc() - start
    } / 10;

    let cold_total: u64 = unsafe {
        let start = intrinsics::rdtsc();
        for _ in 0..10 {
            for i in (0..size / 8).step_by(stride) {
                intrinsics::flush_cache_line(ptr.add(i) as *const u8);
            }
            for i in (0..size / 8).step_by(stride) {
                core::hint::black_box(std::ptr::read(ptr.add(i)));
            }
        }
        intrinsics::rdtsc() - start
    } / 10;

    unsafe { munmap(ptr as *mut libc::c_void, size) };

    (cold_total.saturating_sub(warm_total) / ((size / 8 / stride) as u64)).max(1)
}

pub fn measure_dtlb_latency() -> u64 {
    let page_size = 4096;
    let num_pages = 4096;
    let total_size = num_pages * page_size;

    let ptr = unsafe {
        mmap(
            NULL,
            total_size,
            PROT_READ | PROT_WRITE,
            MAP_ANONYMOUS | MAP_PRIVATE,
            -1,
            0,
        )
    } as *mut u64;

    unsafe {
        for i in 0..(total_size / 8) {
            std::ptr::write(ptr.add(i), i as u64);
        }
    }

    let entries_per_page = page_size / 8;
    let warm_idx = entries_per_page / 2;
    let miss_idx = (num_pages - 1) * entries_per_page + warm_idx;

    let warm_cycles = unsafe {
        let start = intrinsics::rdtsc();
        for _ in 0..1000 {
            core::hint::black_box(std::ptr::read(ptr.add(warm_idx)));
        }
        intrinsics::rdtsc() - start
    } / 1000;

    let cold_cycles = unsafe {
        let start = intrinsics::rdtsc();
        core::hint::black_box(std::ptr::read(ptr.add(miss_idx)));
        intrinsics::rdtsc() - start
    };

    unsafe { munmap(ptr as *mut libc::c_void, total_size) };

    cold_cycles.saturating_sub(warm_cycles).max(1)
}

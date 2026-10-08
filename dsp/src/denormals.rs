//! Numbers too small to be normal taken as nothing.
//!
//! Arithmetic on subnormal floats is some hundred times slower, and a part of modes or a filter
//! dying away has such numbers for seconds (docs/engine/performance.md, section 7). While a
//! [`Flushed`] lives, the thread flushes them to zero; what was set before is put back when it
//! goes. The plugin holds one on the audio thread for a block and in each task of the host's
//! pool, the renderer holds one for a rendering, and the instrument kit holds one on each thread
//! that measures its evening.

/// Numbers too small to be normal taken as nothing on this thread, while it lives.
pub struct Flushed {
    #[cfg(target_arch = "x86_64")]
    before: u32,
}

impl Flushed {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        #[cfg(target_arch = "x86_64")]
        {
            // Flush to zero is bit 15 of the SSE control register, denormals are zero bit 6.
            #[allow(deprecated, unsafe_code)]
            // SAFETY: reading and setting the SSE control register touches nothing else.
            let before = unsafe { std::arch::x86_64::_mm_getcsr() };
            #[allow(deprecated, unsafe_code)]
            // SAFETY: as above; only the two flush bits are added.
            unsafe {
                std::arch::x86_64::_mm_setcsr(before | 0x8040)
            };
            Self { before }
        }
        #[cfg(not(target_arch = "x86_64"))]
        Self {}
    }
}

impl Drop for Flushed {
    fn drop(&mut self) {
        #[cfg(target_arch = "x86_64")]
        #[allow(deprecated, unsafe_code)]
        // SAFETY: puts back what was read in `new`.
        unsafe {
            std::arch::x86_64::_mm_setcsr(self.before)
        };
    }
}

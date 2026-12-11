use std::alloc::Allocator;

use crate::{PaletteIndex, PaletteValue, raw::maybe::MaybeStatic};

static mut BPI_0_CACHE: [usize; 2] = [0usize, usize::MAX];

static mut BPI_16_PALETTE: [usize; 65536] = {
    let mut ret = [0usize; 65536];
    let mut i = 0;
    while i < 65536 {
        ret[i] = i;
        i += 1;
    }
    ret
};

pub struct Palette<A: Allocator> {
    palette: MaybeStatic<[usize], A>,
    cache: MaybeStatic<[usize], A>,
    cache_bits: usize,
    len: usize,
}

impl<A: Allocator + Clone> Palette<A> {
    pub fn new(bits: usize, alloc: A) -> Self {
        if bits == 0 {
            Self {
                palette: unsafe { MaybeStatic::from_static(&mut BPI_0_CACHE[..], alloc.clone()) },
                cache: unsafe { MaybeStatic::from_static(&mut BPI_0_CACHE[..], alloc) },
                cache_bits: 1,
                len: 1,
            }
        } else if bits > 12 {
            Self {
                palette: unsafe {
                    MaybeStatic::from_static(&mut BPI_16_PALETTE[..], alloc.clone())
                },
                cache: unsafe { MaybeStatic::from_static(&mut BPI_16_PALETTE[..], alloc) },
                cache_bits: 65535,
                len: 65536,
            }
        } else {
            let cap = 1 << (bits - 1);
            Self {
                palette: {
                    let mut vec = Vec::with_capacity_in(cap, alloc.clone());
                    vec.resize(cap, 0usize);
                    MaybeStatic::new(vec.into_boxed_slice())
                },
                cache: {
                    let mut vec = Vec::with_capacity_in(cap * 2, alloc);
                    vec.resize(cap * 2, usize::MAX);
                    MaybeStatic::new(vec.into_boxed_slice())
                },
                cache_bits: (cap * 2) - 1,
                len: 0,
            }
        }
    }

    /// Doubles the capacity of the palette.
    pub fn grow(&mut self) {
        if self.cache_bits >= 4095 {
            *self = Self {
                palette: unsafe {
                    MaybeStatic::from_static(&mut BPI_16_PALETTE[..], self.palette.alloc().clone())
                },
                cache: unsafe {
                    MaybeStatic::from_static(&mut BPI_16_PALETTE[..], self.cache.alloc().clone())
                },
                cache_bits: 65535,
                len: 65536,
            }
        } else {
            let old_cap = self.palette.len();
            let new_cap = old_cap * 2;
            self.palette.grow(new_cap, 0usize);
            self.cache.grow(new_cap * 2, usize::MAX);
            self.cache_bits = (new_cap * 2) - 1;
            unsafe { self.rebuild_cache() }
        }
    }

    #[inline]
    pub unsafe fn get_unchecked(&self, p: PaletteIndex) -> PaletteValue {
        unsafe { *self.palette.get_unchecked(p) }
    }

    pub fn as_slice(&self) -> &[usize] {
        &self.palette
    }

    /// Map a value `v` to an index in the palette, returning `None` if
    /// the value does not exist.
    pub fn search(&self, v: PaletteValue) -> Option<PaletteIndex> {
        let mut hash = v & self.cache_bits;
        loop {
            let i = unsafe { *self.cache.get_unchecked(hash) };
            if i == usize::MAX {
                return None;
            }
            assert!(i as usize <= 65535, "{i}");
            let p = unsafe { *self.palette.get_unchecked(i as usize) };
            if p == v {
                return Some(i);
            }
            hash = (hash + 1) & self.cache_bits;
        }
    }

    /// Add a value to the end of the palette.
    /// `v` must not be duplicate.
    /// Will return `None` if the palette is out of space.
    pub fn try_insert(&mut self, v: PaletteValue) -> Option<PaletteIndex> {
        if self.len == self.palette.len() {
            return None;
        }
        let i = self.len;
        self.palette[i] = v;
        self.len += 1;
        unsafe { self.cache_set(i) };
        Some(i)
    }

    /// Writes the value at palette index `i` to its corresponding location in cache.
    ///
    /// # Safety
    /// The value at `i` must not be duplicate, and the cache must have enough capacity.
    #[inline]
    unsafe fn cache_set(&mut self, p: PaletteIndex) {
        let v = self.palette[p];
        let mut hash = v & self.cache_bits;
        loop {
            let j = &mut self.cache[hash];
            if *j == usize::MAX {
                *j = p;
                break;
            }
            hash = (hash + 1) & self.cache_bits;
        }
    }

    /// Rebuilds the cache.
    ///
    /// # Safety
    /// Cache must not be static!
    unsafe fn rebuild_cache(&mut self) {
        self.cache.fill(usize::MAX as usize);
        for i in 0..self.len {
            unsafe { self.cache_set(i) }
        }
    }
}

use std::alloc::{Allocator, Global};

use crate::{
    BufferIndex, PaletteIndex, PaletteValue,
    raw::{bits::Bits, palette::Palette},
};

mod bits;
mod maybe;
mod palette;

pub struct RawPaletteBuffer<A: Allocator = Global> {
    bits: Bits<A>,
    palette: Palette<A>,
}

impl<A: Allocator + Clone> RawPaletteBuffer<A> {
    pub fn new(alloc: A, len: usize, bits: usize) -> Self {
        Self {
            bits: Bits::new(len, bits, None, alloc.clone()).unwrap(),
            palette: Palette::new(bits, alloc),
        }
    }

    pub const fn len(&self) -> usize {
        self.bits.len()
    }

    #[inline]
    pub unsafe fn get_unchecked(&self, i: BufferIndex) -> PaletteValue {
        unsafe { self.palette.get_unchecked(self.bits.get_unchecked(i)) }
    }

    #[inline]
    pub unsafe fn set_unchecked(&mut self, i: BufferIndex, v: PaletteValue) {
        unsafe {
            let p = self.find_or_insert(v);
            self.bits.set_unchecked(i, p);
        }
    }

    #[inline]
    pub unsafe fn replace_unchecked(&mut self, i: BufferIndex, v: PaletteValue) -> PaletteValue {
        unsafe {
            let p_new = self.find_or_insert(v);
            let p_old = self.bits.replace_unchecked(i, p_new);
            self.palette.get_unchecked(p_old)
        }
    }

    #[inline(always)]
    fn find_or_insert(&mut self, v: PaletteValue) -> PaletteIndex {
        match self.palette.search(v) {
            Some(i) => i,
            None => self.insert(v),
        }
    }

    #[inline(never)]
    fn insert(&mut self, v: PaletteValue) -> PaletteIndex {
        match self.palette.try_insert(v) {
            Some(i) => i,
            None => {
                self.bits.expand(self.palette.as_slice());
                self.palette.grow();
                self.palette.try_insert(v).unwrap()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::alloc::Global;

    macro_rules! test_raw {
        ($len:literal, $bits:literal) => {
            let size = 1 << ($bits - 1);
            let mut buf = RawPaletteBuffer::new(Global, $len, $bits);
            for i in 0..$len {
                unsafe {
                    buf.set_unchecked(i, i % size);
                }
            }
            for i in 0..$len {
                unsafe {
                    assert_eq!(buf.get_unchecked(i), i % size);
                }
            }
            for i in 0..$len {
                unsafe {
                    assert_eq!(buf.replace_unchecked(i, (i + 1) % size), i % size);
                }
            }
            for i in 0..$len {
                unsafe {
                    assert_eq!(buf.get_unchecked(i), (i + 1) % size);
                }
            }
        };
    }

    #[test]
    fn raw_palette_1() {
        test_raw!(3910, 1);
    }

    #[test]
    fn raw_palette_2() {
        test_raw!(789, 2);
    }

    #[test]
    fn raw_palette_3() {
        test_raw!(9178, 3);
    }

    #[test]
    fn raw_palette_4() {
        test_raw!(7774, 4);
    }

    #[test]
    fn raw_palette_5() {
        test_raw!(947, 5);
    }

    #[test]
    fn raw_palette_6() {
        test_raw!(8319, 6);
    }

    #[test]
    fn raw_palette_7() {
        test_raw!(4888, 7);
    }

    #[test]
    fn raw_palette_8() {
        test_raw!(12376, 8);
    }

    #[test]
    fn raw_palette_9() {
        test_raw!(11690, 9);
    }

    #[test]
    fn raw_palette_10() {
        test_raw!(9776, 10);
    }

    #[test]
    fn raw_palette_11() {
        test_raw!(6555, 11);
    }

    #[test]
    fn raw_palette_12() {
        test_raw!(9581, 12);
    }

    #[test]
    fn raw_palette_16() {
        test_raw!(65536, 16);
    }
}

//! Mostly from: https://github.com/azalea-rs/azalea/blob/b65fa8cf1bb957976cefa926b9b500d44767d806/azalea-world/src/bit_storage.rs

use std::alloc::Allocator;

use crate::{BufferIndex, PaletteIndex, raw::maybe::MaybeStatic};

static mut BPI_0_BITS: [u64; 1] = [0];

/// fast constant division
#[rustfmt::skip]
const MAGIC: [(i32, i32, u32); 64] = [
    // mul, add, shift
    (1, 0, 0), // divide by 1
    (1, 0, 1), // divide by 2, etc
    (0x55555555, 0x55555555, 32),
    (1, 0, 2),
    (0x33333333, 0x33333333, 32),
    (0x2AAAAAAA, 0x2AAAAAAA, 32),
    (0x24924924, 0x24924924, 32),
    (1, 0, 3),
    (0x1C71C71C, 0x1C71C71C, 32),
    (0x19999999, 0x19999999, 32),
    (0x1745D174, 0x1745D174, 32),
    (0x15555555, 0x15555555, 32),
    (0x13B13B13, 0x13B13B13, 32),
    (0x12492492, 0x12492492, 32),
    (0x11111111, 0x11111111, 32),
    (1, 0, 4),
    (0xF0F0F0F, 0xF0F0F0F, 32),
    (0xE38E38E, 0xE38E38E, 32),
    (0xD79435E, 0xD79435E, 32),
    (0x7FFFFFF8, 0x7FFFFFF8, 32),
    (0xC30C30C, 0xC30C30C, 32),
    (0xBA2E8BA, 0xBA2E8BA, 32),
    (0xB21642C, 0xB21642C, 32),
    (0xAAAAAAA, 0xAAAAAAA, 32),
    (0xA3D70A3, 0xA3D70A3, 32),
    (0x9D89D89, 0x9D89D89, 32),
    (0x97B425E, 0x97B425E, 32),
    (0x9249249, 0x9249249, 32),
    (0x8D3DCB0, 0x8D3DCB0, 32),
    (0x8888888, 0x8888888, 32),
    (0x8421084, 0x8421084, 32),
    (1, 0, 5),
    (0x7C1F07C, 0x7C1F07C, 32),
    (0x7878787, 0x7878787, 32),
    (0x7507507, 0x7507507, 32),
    (0x71C71C7, 0x71C71C7, 32),
    (0x6EB3E45, 0x6EB3E45, 32),
    (0x6BCA1AF, 0x6BCA1AF, 32),
    (0x6906906, 0x6906906, 32),
    (0x6666666, 0x6666666, 32),
    (0x63E7063, 0x63E7063, 32),
    (0x6186186, 0x6186186, 32),
    (0x5F417D0, 0x5F417D0, 32),
    (0x5D1745D, 0x5D1745D, 32),
    (0x5B05B05, 0x5B05B05, 32),
    (0x590B216, 0x590B216, 32),
    (0x572620A, 0x572620A, 32),
    (0x5555555, 0x5555555, 32),
    (0x5397829, 0x5397829, 32),
    (0x51EB851, 0x51EB851, 32),
    (0x5050505, 0x5050505, 32),
    (0x4EC4EC4, 0x4EC4EC4, 32),
    (0x4D4873E, 0x4D4873E, 32),
    (0x4BDA12F, 0x4BDA12F, 32),
    (0x4A7904A, 0x4A7904A, 32),
    (0x4924924, 0x4924924, 32),
    (0x47DC11F, 0x47DC11F, 32),
    (0x469EE58, 0x469EE58, 32),
    (0x456C797, 0x456C797, 32),
    (0x4444444, 0x4444444, 32),
    (0x4325C53, 0x4325C53, 32),
    (0x4210842, 0x4210842, 32),
    (0x4104104, 0x4104104, 32),
    (1, 0, 6),
];

pub struct Bits<A: Allocator> {
    data: MaybeStatic<[u64], A>,
    bits: usize,
    mask: u64,
    values_per_long: usize,
    divide_mul: i32,
    divide_add: i32,
    divide_shift: u32,
    len: usize,
}

impl<A: Allocator + Clone> Bits<A> {
    /// Create a new `Bits` instance.
    ///
    /// - len: The number of values stored.
    /// - bits: The bit-width of each value, as specified by the length of the palette.
    ///
    /// # Constraints
    ///
    /// - `bits` is less than or equal to than 16.
    /// - Length of `data` is equal to `len.div_ceil(64 / bits)`.
    pub fn new(
        len: usize,
        bits: usize,
        data: Option<Box<[u64], A>>,
        alloc: A,
    ) -> Result<Self, Option<Box<[u64], A>>> {
        if bits > 16 {
            return Err(data);
        }
        if bits == 0 {
            return Ok(Self {
                data: unsafe { MaybeStatic::from_static(&mut BPI_0_BITS[..], alloc) },
                values_per_long: 0,
                mask: 0,
                divide_add: 0,
                divide_mul: 0,
                divide_shift: 0,
                bits,
                len,
            });
        }
        let values_per_long = 64 / bits;
        let magic_index = values_per_long - 1;
        let (divide_mul, divide_add, divide_shift) = MAGIC[magic_index];
        let calculated_length = len.div_ceil(values_per_long);
        let mask = (1 << bits) - 1;
        Ok(Self {
            data: match data {
                None => {
                    let mut vec = Vec::new_in(alloc);
                    vec.resize(calculated_length, 0u64);
                    MaybeStatic::new(vec.into_boxed_slice())
                }
                Some(data) => {
                    if data.len() != calculated_length {
                        return Err(Some(data));
                    }
                    MaybeStatic::new(data)
                }
            },
            bits,
            mask,
            values_per_long,
            divide_mul,
            divide_add,
            divide_shift,
            len,
        })
    }

    /// The number of values in the buffer.
    /// This is NOT the number of cells!
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Increase the bit-width of stored indices by 1.
    ///
    /// # Expansion beyond BPI=12.
    /// When BPI=12, the palette will begin using a static cache / palette of BPI=16.
    /// The `palette` argument is given so this function can migrate values to their new, linear value.
    pub fn expand(&mut self, palette: &[usize]) {
        if self.bits == 0 {
            *self = Self::new(self.len, 1, None, self.data.alloc().clone()).unwrap();
        } else if self.bits > 12 {
            let old = core::mem::replace(
                self,
                Self::new(self.len, 16, None, self.data.alloc().clone()).unwrap(),
            );
            for i in 0..self.len {
                let oldv = unsafe { old.get_unchecked(i) };
                let newv = palette[oldv as usize];
                unsafe { self.set_unchecked(i, newv) }
            }
        } else {
            let old = core::mem::replace(
                self,
                Self::new(self.len, self.bits + 1, None, self.data.alloc().clone()).unwrap(),
            );
            for i in 0..self.len {
                unsafe { self.set_unchecked(i, old.get_unchecked(i)) }
            }
        }
    }

    /// Get the index of the cell (u64) containing the value at the index.
    #[inline]
    fn cell_index(&self, index: BufferIndex) -> PaletteIndex {
        let mul = self.divide_mul as u32 as u64;
        let add = self.divide_add as u32 as u64;
        let shift = self.divide_shift;
        (((index as u64 * mul) + add) >> shift) as PaletteIndex
    }

    /// Get the value at `i`.
    ///
    /// # Safety
    /// `i` must be in-bounds.
    #[inline]
    pub unsafe fn get_unchecked(&self, i: BufferIndex) -> PaletteIndex {
        let cell_index = self.cell_index(i);
        let cell = unsafe { self.data.get_unchecked(cell_index) };
        panic!("{cell}, {cell_index}, {i}, {}", self.values_per_long);
        let bit_index = (i - cell_index * self.values_per_long) * self.bits;
        ((cell >> bit_index) & self.mask) as PaletteIndex
    }

    /// Write the value at `i`.
    ///
    /// # Safety
    /// `i` must be in-bounds.
    #[inline]
    pub unsafe fn set_unchecked(&mut self, i: BufferIndex, p: PaletteIndex) {
        let cell_index = self.cell_index(i);
        let cell = unsafe { self.data.get_unchecked_mut(cell_index) };
        let bit_index = (i - cell_index * self.values_per_long) * self.bits;
        *cell = (*cell & !(self.mask << bit_index)) | ((p as u64 & self.mask) << bit_index);
    }

    /// Write the value at `i`, returning the previous value.
    ///
    /// # Safety
    /// `i` must be in-bounds.
    #[inline]
    pub unsafe fn replace_unchecked(&mut self, i: BufferIndex, p: PaletteIndex) -> PaletteIndex {
        let cell_index = self.cell_index(i);
        let cell = &mut self.data[cell_index];
        let bit_index = (i - cell_index * self.values_per_long) * self.bits;
        let old_value = (*cell >> (bit_index as u64)) & self.mask;
        *cell = (*cell & !(self.mask << bit_index)) | ((p as u64 & self.mask) << bit_index);
        old_value as PaletteIndex
    }
}

#[cfg(test)]
mod tests {
    use std::alloc::Global;

    use super::*;

    macro_rules! test_get_set {
        ($len:literal, $bits:literal) => {
            let mut bits = Bits::new($len, $bits, None, Global).unwrap();
            let size = 1 << ($bits - 1);
            for i in 0..$len {
                unsafe { bits.set_unchecked(i, i % size) };
            }
            for i in 0..$len {
                unsafe {
                    assert_eq!(bits.get_unchecked(i), i % size);
                }
                unsafe { assert_eq!(bits.replace_unchecked(i, (i + 1) % size), i % size) }
                unsafe { assert_eq!(bits.get_unchecked(i), (i + 1) % size) }
            }
            assert_eq!(bits.bits, $bits);
        };
    }

    macro_rules! test_expansion {
        ($len:literal, $bits:literal) => {
            let mut bits = Bits::new($len, $bits, None, Global).unwrap();
            let size = 1 << ($bits - 1);
            for i in 0..$len {
                unsafe { bits.set_unchecked(i, i % size) };
            }
            let palette = Vec::from_iter((0..$bits).map(|i| i));
            bits.expand(&palette);
            for i in 0..$len {
                unsafe { assert_eq!(bits.get_unchecked(i), i % size) }
            }
            let size2 = 1 << (($bits + 1) - 1);
            for i in 0..$len {
                unsafe { assert_eq!(bits.replace_unchecked(i, i % (size2 + 1)), i % size) }
            }
            for i in 0..$len {
                unsafe { assert_eq!(bits.get_unchecked(i), i % (size2 + 1)) }
            }
            if $bits != 12 {
                assert_eq!(bits.bits, $bits + 1);
            } else {
                assert_eq!(bits.bits, 16);
            }
        };
    }

    #[test]
    fn test_expand_1_2() {
        test_expansion!(3198, 1);
    }

    #[test]
    fn test_expand_2_3() {
        test_expansion!(3191, 2);
    }

    #[test]
    fn test_expand_3_4() {
        test_expansion!(7284, 3);
    }

    #[test]
    fn test_expand_4_5() {
        test_expansion!(9183, 4);
    }

    #[test]
    fn test_expand_5_6() {
        test_expansion!(8711, 5);
    }

    #[test]
    fn test_expand_6_7() {
        test_expansion!(12311, 6);
    }

    #[test]
    fn test_expand_7_8() {
        test_expansion!(11334, 7);
    }

    #[test]
    fn test_expand_8_9() {
        test_expansion!(16839, 8);
    }

    #[test]
    fn test_expand_9_10() {
        test_expansion!(15691, 9);
    }

    #[test]
    fn test_expand_10_11() {
        test_expansion!(3772, 10);
    }

    #[test]
    fn test_expand_11_12() {
        test_expansion!(14959, 11);
    }

    #[test]
    fn test_expand_12_16() {
        test_expansion!(9183, 4);
    }

    #[test]
    fn test_bits_0() {
        let mut bits = Bits::new(4096, 0, None, Global).unwrap();
        for i in 0..4096 {
            unsafe { assert_eq!(bits.get_unchecked(i), 0) }
            unsafe { bits.set_unchecked(i, 0) };
        }
        for i in 0..4096 {
            unsafe {
                assert_eq!(bits.get_unchecked(i), 0);
            }
            unsafe {
                assert_eq!(bits.replace_unchecked(i, 0), 0);
            }
        }
    }

    #[test]
    fn test_bits_1() {
        test_get_set!(157, 1);
    }

    #[test]
    fn test_bits_2() {
        test_get_set!(851, 2);
    }

    #[test]
    fn test_bits_3() {
        test_get_set!(983, 3);
    }

    #[test]
    fn test_bits_4() {
        test_get_set!(1084, 4);
    }

    #[test]
    fn test_bits_5() {
        test_get_set!(9841, 5);
    }

    #[test]
    fn test_bits_6() {
        test_get_set!(3217, 6);
    }

    #[test]
    fn test_bits_7() {
        test_get_set!(3911, 7);
    }

    #[test]
    fn test_bits_8() {
        test_get_set!(4819, 8);
    }

    #[test]
    fn test_bits_9() {
        test_get_set!(2391, 9);
    }

    #[test]
    fn test_bits_10() {
        test_get_set!(4761, 10);
    }

    #[test]
    fn test_bits_11() {
        test_get_set!(5912, 11);
    }

    #[test]
    fn test_bits_12() {
        test_get_set!(6714, 12);
    }

    #[test]
    fn test_bits_13() {
        test_get_set!(9192, 13);
    }

    #[test]
    fn test_bits_14() {
        test_get_set!(18192, 14);
    }

    #[test]
    fn test_bits_15() {
        test_get_set!(38391, 15);
    }

    #[test]
    fn test_bits_16() {
        test_get_set!(65536, 16);
    }
}

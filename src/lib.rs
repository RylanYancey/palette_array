use std::{
    alloc::{Allocator, Global, Layout},
    io,
    ptr::NonNull,
};

/// An entry in the palette, which may be at any index within the palette.
type PaletteValue = usize;

/// An index in the palette, which corresponds to an entry.
type PaletteIndex = usize;

/// An index in the array buffer, in the range [0,N)
type BufferIndex = usize;

static DEFAULT_PALETTE: [usize; 2] = [0usize, usize::MAX];
static mut DEFAULT_CELLS: [usize; 1] = [0usize];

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

pub struct PaletteArray<const N: usize, A: Allocator = Global> {
    /// Storage buffer for palette values.
    palette: NonNull<usize>,

    /// Storage buffer for palette lookup during assignment.
    /// Used to resolve palette values to palette indices.
    cache: NonNull<usize>,

    /// Storage buffer for cells.
    cells: NonNull<u64>,

    /// The number of bits needed to store a palette index.
    index_width: usize,

    /// Same as `mask`, but with an extra bit.
    cache_bits: usize,

    /// Bitmask of the first index_width bits.
    /// When index_width is 4, this is 0b1111.
    mask: u64,

    /// Number of values stored in one u64 cell.
    values_per_cell: usize,

    // Magic constants for bitfield manipulation
    divide_mul: i32,
    divide_add: i32,
    divide_shift: u8,

    /// The number of values in the palette.
    palette_len: usize,

    /// Number of palette values the palette can store before faulting.
    palette_cap: u32,

    ///
    alloc: A,
}

impl<const N: usize> PaletteArray<N, Global> {
    pub fn new(palette_len: usize) -> Self {
        Self::new_in(palette_len, Global)
    }

    pub fn from_reader<R: io::Read>(reader: R) -> io::Result<Self> {
        Self::from_reader_in(reader, Global)
    }
}

impl<const N: usize, A: Allocator + Clone> PaletteArray<N, A> {
    #[allow(static_mut_refs)]
    pub fn new_in(palette_cap: usize, alloc: A) -> Self {
        if palette_cap <= 1 {
            let ptr = unsafe { NonNull::new_unchecked(&DEFAULT_PALETTE[..] as *const _ as *mut _) };
            Self {
                palette: ptr,
                cache: ptr,
                cells: unsafe {
                    NonNull::new_unchecked(&mut DEFAULT_CELLS[..] as *const _ as *mut _)
                },
                index_width: 0,
                cache_bits: 1,
                mask: 0,
                values_per_cell: 0,
                divide_add: 0,
                divide_mul: 0,
                divide_shift: 0,
                palette_len: 1,
                palette_cap: 1,
                alloc,
            }
        } else {
            let palette_cap = palette_cap.next_power_of_two();
            let index_width = palette_cap.trailing_zeros() as usize;
            let mask = (1 << index_width) - 1;
            let cache_bits = (1 << (index_width + 1)) - 1;
            let values_per_cell = 64 / index_width;
            let (divide_mul, divide_add, divide_shift) = MAGIC[values_per_cell - 1];
            let mut ret = Self {
                palette: alloc
                    .allocate_zeroed(Layout::array::<usize>(palette_cap).unwrap())
                    .unwrap()
                    .cast::<usize>(),
                cache: alloc
                    .allocate(Layout::array::<usize>(palette_cap * 2).unwrap())
                    .unwrap()
                    .cast::<usize>(),
                cells: alloc
                    .allocate_zeroed(Layout::array::<u64>(N.div_ceil(values_per_cell)).unwrap())
                    .unwrap()
                    .cast::<u64>(),
                index_width,
                mask,
                cache_bits,
                values_per_cell,
                divide_add,
                divide_mul,
                divide_shift: divide_shift as u8,
                palette_cap: palette_cap as u32,
                palette_len: 0,
                alloc,
            };
            ret.rebuild_cache();
            return ret;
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

    #[inline]
    pub fn get(&self, b: BufferIndex) -> Option<PaletteValue> {
        if b >= N {
            None
        } else {
            Some(unsafe { self.get_unchecked(b) })
        }
    }

    #[inline]
    pub unsafe fn get_unchecked(&self, b: BufferIndex) -> PaletteValue {
        let cell_index = self.cell_index(b);
        let cell = unsafe { self.cells.add(cell_index).read() };
        let bit_index = (b - cell_index * self.values_per_cell) * self.index_width;
        let pidx = ((cell >> bit_index) as u64 & self.mask) as PaletteIndex;
        unsafe { self.palette.add(pidx).read() }
    }

    #[inline]
    pub fn set(&mut self, b: BufferIndex, v: PaletteValue) {
        assert!(b < N, "Index was {b} but length was {N}.");
        unsafe { self.set_unchecked(b, v) }
    }

    #[inline]
    pub unsafe fn set_unchecked(&mut self, b: BufferIndex, v: PaletteValue) {
        let p = self.find_or_insert(v);
        let cell_index = self.cell_index(b);
        let cell = unsafe { self.cells.add(cell_index).as_mut() };
        let bit_index = (b - cell_index * self.values_per_cell) * self.index_width;
        *cell = (*cell & !(self.mask << bit_index)) | ((p as u64 & self.mask) << bit_index);
    }

    #[inline]
    pub fn replace(&mut self, b: BufferIndex, v: PaletteValue) -> Option<PaletteValue> {
        if b >= N {
            None
        } else {
            Some(unsafe { self.replace_unchecked(b, v) })
        }
    }

    #[inline]
    pub unsafe fn replace_unchecked(&mut self, b: BufferIndex, v: PaletteValue) -> PaletteValue {
        let p = self.find_or_insert(v);
        let cell_index = self.cell_index(b);
        let cell = unsafe { self.cells.add(cell_index).as_mut() };
        let bit_index = (b - cell_index * self.values_per_cell) * self.index_width;
        let old_value = (*cell >> (bit_index as u64)) & self.mask;
        *cell = (*cell & !(self.mask << bit_index)) | ((p as u64 & self.mask) << bit_index);
        unsafe { self.palette.add(old_value as PaletteIndex).read() }
    }

    #[inline(always)]
    fn find_or_insert(&mut self, v: PaletteValue) -> PaletteIndex {
        let mut hash = v & self.cache_bits;
        loop {
            let i = unsafe { self.cache.add(hash).read() };
            if i == usize::MAX {
                return self.palette_insert(v);
            }
            let p = unsafe { self.palette.add(i as usize).read() };
            if p == v {
                return i;
            }
            hash = (hash + 1) & self.cache_bits;
        }
    }

    #[inline(never)]
    fn palette_insert(&mut self, v: PaletteValue) -> PaletteIndex {
        if self.palette_len as u32 >= self.palette_cap {
            unsafe { self.grow() }
        }
        let i = self.palette_len;
        unsafe {
            self.palette.add(i).write(v);
            self.cache_insert(i);
        }
        self.palette_len += 1;
        i
    }

    #[inline(never)]
    unsafe fn grow(&mut self) {
        let new_cap = self.palette_cap as usize * 2;
        let mut new = Self::new_in(new_cap, self.alloc.clone());
        unsafe {
            // initialize palette & cache
            self.palette
                .copy_to_nonoverlapping(new.palette, self.palette_len);
            new.palette_len = self.palette_len;
            new.rebuild_cache();

            // copy values from old buffer
            for i in 0..N {
                let v = self.get_unchecked(i);
                new.set_unchecked(i, v);
            }
        }
        *self = new;
    }

    fn rebuild_cache(&mut self) {
        unsafe {
            self.cache
                .write_bytes(u8::MAX, self.palette_cap as usize * 2);
        }
        for i in 0..self.palette_len {
            let p = unsafe { self.palette.add(i).read() };
            unsafe { self.cache_insert(p) }
        }
    }

    /// Safety: `p` must not be duplicate!
    #[inline(always)]
    unsafe fn cache_insert(&mut self, p: PaletteIndex) {
        let v = unsafe { self.palette.add(p).read() };
        let mut hash = v & self.cache_bits;
        loop {
            let j = unsafe { self.cache.add(hash).as_mut() };
            if *j == usize::MAX {
                *j = p;
                break;
            }
            hash = (hash + 1) & self.cache_bits;
        }
    }

    pub fn iter<'a>(&'a self) -> Iter<'a, N, A> {
        Iter {
            array: self,
            curr: 0,
        }
    }

    pub fn into_writer<W: io::Write>(&self, mut writer: W) -> io::Result<()> {
        writer.write_all(&self.palette_len.to_le_bytes())?;
        if self.palette_len > 1 {
            for i in 0..self.palette_len {
                let v = unsafe { self.palette.add(i).read() };
                writer.write_all(&v.to_le_bytes())?;
            }
            let cell_count = N.div_ceil(self.values_per_cell);
            for i in 0..cell_count {
                let v = unsafe { self.cells.add(i).read() };
                writer.write_all(&v.to_le_bytes())?;
            }
        }
        Ok(())
    }

    pub fn from_reader_in<R: io::Read>(mut reader: R, alloc: A) -> io::Result<Self> {
        let mut buf = [0u8; 8];

        reader.read_exact(&mut buf)?;
        let palette_len = u64::from_le_bytes(buf) as usize;

        let mut ret = Self::new_in(palette_len, alloc);
        ret.palette_len = palette_len;

        // copy palette and build cache
        for i in 0..palette_len {
            reader.read_exact(&mut buf)?;
            let v = u64::from_le_bytes(buf) as usize;
            unsafe {
                ret.palette.add(i).write(v);
            }
        }
        ret.rebuild_cache();

        // copy cells
        let cell_count = N.div_ceil(ret.values_per_cell);
        for i in 0..cell_count {
            reader.read_exact(&mut buf)?;
            let v = u64::from_le_bytes(buf);
            unsafe {
                ret.cells.add(i).write(v);
            }
        }

        todo!()
    }
}

impl<const N: usize, A: Allocator> Drop for PaletteArray<N, A> {
    fn drop(&mut self) {
        if self.palette_cap > 1 {
            unsafe {
                self.alloc.deallocate(
                    self.palette.cast::<u8>(),
                    Layout::array::<usize>(self.palette_cap as usize).unwrap(),
                );
                self.alloc.deallocate(
                    self.cache.cast::<u8>(),
                    Layout::array::<usize>(self.palette_cap as usize * 2).unwrap(),
                );
                self.alloc.deallocate(
                    self.cells.cast::<u8>(),
                    Layout::array::<u64>(N.div_ceil(self.values_per_cell)).unwrap(),
                )
            }
        }
    }
}

pub struct Iter<'a, const N: usize, A: Allocator = Global> {
    array: &'a PaletteArray<N, A>,
    curr: usize,
}

impl<'a, const N: usize, A: Allocator + Clone> Iterator for Iter<'a, N, A> {
    type Item = usize;

    fn next(&mut self) -> Option<Self::Item> {
        if self.curr == N {
            None
        } else {
            let v = self.array.get(self.curr);
            self.curr += 1;
            v
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::PaletteArray;

    macro_rules! test_palette_array {
        ($buffer_len:literal, $palette_len:literal) => {
            let mut arr = PaletteArray::<$buffer_len>::new($palette_len);
            for i in 0..$buffer_len {
                assert_eq!(arr.get(i), Some(0), "(Assertion A) index: {i}");
                arr.set(i, i % $palette_len);
            }
            for i in 0..$buffer_len {
                assert_eq!(
                    arr.get(i),
                    Some(i % $palette_len),
                    "(Assertion B) index: {i}"
                );
                assert_eq!(
                    arr.replace(i, (i + 1) % $palette_len),
                    Some(i % $palette_len),
                    "(Assertion C) index: {i}"
                );
            }
            for i in 0..$buffer_len {
                assert_eq!(
                    arr.get(i),
                    Some((i + 1) % $palette_len),
                    "(Assertion D) index: {i}"
                );
            }
        };
    }

    #[test]
    fn palette_array_0() {
        let mut arr = PaletteArray::<334>::new(0);
        for i in 0..334 {
            assert_eq!(arr.get(i), Some(0));
            arr.set(i, 0);
        }
        for i in 0..334 {
            assert_eq!(arr.get(i), Some(0));
        }
    }

    #[test]
    fn palette_array_1() {
        test_palette_array!(981, 2);
    }

    #[test]
    fn palette_array_2() {
        test_palette_array!(799, 4);
    }

    #[test]
    fn palette_array_3() {
        test_palette_array!(1024, 8);
    }

    #[test]
    fn palette_array_4() {
        test_palette_array!(1282, 16);
    }

    #[test]
    fn palette_array_5() {
        test_palette_array!(1397, 32);
    }

    #[test]
    fn palette_array_6() {
        test_palette_array!(1588, 64);
    }

    #[test]
    fn palette_array_7() {
        test_palette_array!(1761, 128);
    }

    #[test]
    fn palette_array_8() {
        test_palette_array!(1944, 256);
    }

    #[test]
    fn grow() {
        let mut arr = PaletteArray::<4096>::new(0);
        for i in 1..12 {
            let j = i - 1;
            let prev_palette_len = 1 << j;
            let curr_palette_len = 1 << i;
            for k in 0..4096 {
                if k % 3 == 1 {
                    assert_eq!(arr.get(k), Some(k % prev_palette_len));
                    arr.set(k, k % curr_palette_len);
                } else {
                    assert_eq!(
                        arr.replace(k, k % curr_palette_len),
                        Some(k % prev_palette_len)
                    );
                }
            }
        }
    }
}

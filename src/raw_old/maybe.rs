use std::{alloc::Allocator, ptr::NonNull};

/// A type which is either owned or borrowed from a static, similar to a Cow.
///
/// Works similar to `Option<Box<T>>`, using a single bit as a boolean.
pub(crate) struct MaybeStatic<T: ?Sized, A: Allocator>(NonNull<T>, A);

impl<T: ?Sized, A: Allocator> MaybeStatic<T, A> {
    pub fn new(ptr: Box<T, A>) -> Self {
        let (ptr, alloc) = Box::into_raw_with_allocator(ptr);
        Self(unsafe { NonNull::new_unchecked(ptr) }, alloc)
    }

    pub fn from_static(ptr: &'static mut T, alloc: A) -> Self {
        Self(
            NonNull::new((ptr as *const T).map_addr(|a| a | 1) as *mut T).unwrap(),
            alloc,
        )
    }

    pub fn is_static(&self) -> bool {
        self.0.as_ptr().addr() & 1 == 1
    }

    pub fn alloc(&self) -> &A {
        &self.1
    }
}

impl<U: Copy, A: Allocator + Clone> MaybeStatic<[U], A> {
    /// Increase the capacity of the slice.
    pub fn grow(&mut self, new_len: usize, fill: U) {
        let mut vec = Vec::with_capacity_in(new_len, self.1.clone());
        vec.extend_from_slice(&*self);
        vec.resize(new_len, fill);
        *self = Self::new(vec.into_boxed_slice())
    }
}

impl<T: ?Sized, A: Allocator> core::ops::Deref for MaybeStatic<T, A> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        unsafe { self.0.as_ref() }
    }
}

impl<T: ?Sized, A: Allocator> core::ops::DerefMut for MaybeStatic<T, A> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        unsafe { self.0.as_mut() }
    }
}

impl<T: ?Sized, A: Allocator> Drop for MaybeStatic<T, A> {
    fn drop(&mut self) {
        if !self.is_static() {
            unsafe { drop(Box::from_raw(self.0.as_ptr())) };
        }
    }
}

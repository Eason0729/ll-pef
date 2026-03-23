use std::{
    alloc::{AllocError, Allocator, Layout},
    ffi::c_void,
    ptr::{self, null_mut},
    slice,
    sync::Mutex,
    usize,
};

use rustix::mm::{mmap_anonymous, munmap, MapFlags, ProtFlags};

const POW_PAGE_SIZE: usize = 12;
const PAGE_SIZE: usize = 1 << POW_PAGE_SIZE;
const CACHE_LINE_SIZE: usize = 64;

/// Partially filled page
struct Page(*mut c_void);

impl Page {
    // Create a new page by mmaping an anonymous region
    fn new() -> Self {
        let map_result = unsafe {
            mmap_anonymous(
                null_mut(),
                PAGE_SIZE,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::PRIVATE,
            )
        };
        match map_result {
            Ok(ptr) => Self(ptr),
            Err(errno) => {
                panic!("mmap failed: {:?}", errno);
            }
        }
    }
    /// Clean up the page by unmapping the memory
    ///
    /// It's safe because ptr dereference is unsafe.
    ///
    /// Caller must guarantee that the pointer obtained will
    /// never be dereferenced after this call.
    fn clean(self) {
        unsafe { munmap(self.0, PAGE_SIZE).ok() };
    }
}

/// An allocator that randomizes the address of allocated memory
///
/// The Allocator support fixed amount of memory allocation
///
/// Max amount of allocation is: `<amount each page hold>` * `C`
///
/// Allocations are randomized using round-robin.
///
/// Also, it leaks.
pub struct RandomizeAllocator {
    /// (Index of page, Offset(in layout) of next chunk) used in next allocation
    interated_round: Mutex<(usize, usize)>,
    /// How many element each page can hold
    page_size: usize,
    pages: Vec<Page>,
    layout: Layout,
    alloc_size: usize,
}

impl RandomizeAllocator {
    /// Creates a new `RandomizeAllocator` that can allocate `pages` of memory.
    ///
    /// ## Safety
    /// The allocator is unsafe because it only support fixed amount of allocation.
    ///
    /// The allocator is also unsafe because it only supports a single `Layout`.
    ///
    /// The Layout must align to system page(4K on usual system)
    #[allow(unused)]
    pub unsafe fn new(layout: Layout, min_alloc: usize) -> Self {
        let alloc_size = layout.size().max(CACHE_LINE_SIZE);
        let page_size = PAGE_SIZE / alloc_size;
        let num_pages = min_alloc.div_ceil(page_size);

        let pages = Vec::from_iter((0..num_pages).map(|_| Page::new()));

        Self {
            interated_round: Mutex::new((0, 0)),
            page_size,
            pages,
            layout,
            alloc_size,
        }
    }

    /// Cleans up the allocator by freeing all allocated pages.
    ///
    /// ## Safety
    /// This method is unsafe because it frees the memory allocated by the allocator.
    #[allow(unused)]
    pub unsafe fn clean(self) {
        for page in self.pages {
            page.clean();
        }
    }
}

unsafe impl Allocator for RandomizeAllocator {
    fn allocate(&self, layout: Layout) -> Result<ptr::NonNull<[u8]>, AllocError> {
        assert_eq!(layout.align(), self.layout.align());
        assert_eq!(layout.size(), self.layout.size());

        let (iteration, offset) = {
            let mut lock = self.interated_round.lock().unwrap();
            let current = *lock;
            lock.0 += 1;
            if lock.0 >= self.pages.len() {
                lock.0 = 0;
                lock.1 += 1;
            }
            current
        };

        assert!(offset < self.page_size);

        let ptr = unsafe {
            let ptr = self.pages[iteration]
                .0
                .offset((offset * self.alloc_size) as isize);
            let slice = slice::from_raw_parts_mut::<u8>(ptr as *mut u8, layout.size());
            ptr::NonNull::from_mut(slice)
        };

        Ok(ptr)
    }

    unsafe fn deallocate(&self, _: ptr::NonNull<u8>, layout: Layout) {
        assert_eq!(layout.align(), self.layout.align());
        assert_eq!(layout.size(), self.layout.size());
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn test_allocate_returns_valid_pointer() {
        let layout = Layout::from_size_align(64, 64).unwrap();
        let allocator = unsafe { RandomizeAllocator::new(layout, 128) };
        let ptr = allocator.allocate(layout).unwrap();
        assert_eq!(ptr.len(), 64);
        unsafe { allocator.clean() };
    }

    #[test]
    fn test_allocate_round_robin_distribution() {
        let layout = Layout::from_size_align(64, 64).unwrap();
        let allocator = unsafe { RandomizeAllocator::new(layout, 256) };
        let pages_ptrs: Vec<*mut c_void> = (0..4)
            .map(|_| allocator.allocate(layout).unwrap().as_ptr() as *mut c_void)
            .collect();
        for ptr in &pages_ptrs {
            assert!(!ptr.is_null());
        }
        assert_ne!(pages_ptrs[0], pages_ptrs[1]);
        unsafe { allocator.clean() };
    }

    #[test]
    fn test_allocate_wraps_to_next_offset() {
        let layout = Layout::from_size_align(64, 64).unwrap();
        let allocator = unsafe { RandomizeAllocator::new(layout, 256) };
        let ptr0 = allocator.allocate(layout).unwrap().as_ptr() as *mut c_void;
        let ptr4 = allocator.allocate(layout).unwrap().as_ptr() as *mut c_void;
        let ptr8 = allocator.allocate(layout).unwrap().as_ptr() as *mut c_void;
        assert_ne!(ptr0, ptr4);
        assert_ne!(ptr4, ptr8);
        unsafe { allocator.clean() };
    }

    #[test]
    fn test_allocate_wrong_layout_panics() {
        let layout = Layout::from_size_align(64, 64).unwrap();
        let allocator = unsafe { RandomizeAllocator::new(layout, 128) };
        let wrong_layout = Layout::from_size_align(128, 64).unwrap();
        let result = std::panic::catch_unwind(|| allocator.allocate(wrong_layout));
        assert!(result.is_err());
        unsafe { allocator.clean() };
    }

    #[test]
    fn test_allocate_wrong_align_panics() {
        let layout = Layout::from_size_align(64, 64).unwrap();
        let allocator = unsafe { RandomizeAllocator::new(layout, 128) };
        let wrong_layout = Layout::from_size_align(64, 128).unwrap();
        let result = std::panic::catch_unwind(|| allocator.allocate(wrong_layout));
        assert!(result.is_err());
        unsafe { allocator.clean() };
    }

    #[test]
    fn test_deallocate_does_not_panic() {
        let layout = Layout::from_size_align(64, 64).unwrap();
        let allocator = unsafe { RandomizeAllocator::new(layout, 128) };
        let ptr = allocator.allocate(layout).unwrap();
        unsafe { allocator.deallocate(ptr.cast(), layout) };
        unsafe { allocator.clean() };
    }

    #[test]
    fn test_allocator_min_alloc_calculation() {
        let layout = Layout::from_size_align(128, 128).unwrap();
        let allocator = unsafe { RandomizeAllocator::new(layout, 512) };
        assert_eq!(allocator.page_size, PAGE_SIZE / 128);
        assert_eq!(allocator.pages.len(), 16);
        unsafe { allocator.clean() };
    }

    #[test]
    fn test_allocated_regions_do_not_overlap() {
        #[repr(C)]
        struct Data {
            value: u64,
            checksum: u64,
        }
        let layout = Layout::from_size_align(16, 16).unwrap();
        let allocator = unsafe { RandomizeAllocator::new(layout, 4096) };
        let page_size = allocator.page_size;
        let num_allocs = page_size;
        let mut ptrs: Vec<std::ptr::NonNull<Data>> = (0..num_allocs)
            .map(|_| allocator.allocate(layout).unwrap().cast::<Data>())
            .collect();
        for (i, ptr) in ptrs.iter_mut().enumerate() {
            unsafe {
                ptr.as_mut().value = i as u64;
                ptr.as_mut().checksum = !(i as u64);
            }
        }
        for (i, ptr) in ptrs.iter().enumerate() {
            unsafe {
                assert_eq!(
                    ptr.as_ref().value,
                    i as u64,
                    "value mismatch at index {}",
                    i
                );
                assert_eq!(
                    ptr.as_ref().checksum,
                    !(i as u64),
                    "checksum mismatch at index {}",
                    i
                );
            }
        }
        unsafe { allocator.clean() };
    }

    #[test]
    fn test_box_with_custom_allocator() {
        use std::boxed::Box;

        #[derive(Debug, PartialEq)]
        struct MyStruct {
            x: u64,
            y: u64,
        }

        let layout = Layout::new::<MyStruct>();
        let allocator = unsafe { RandomizeAllocator::new(layout, 256) };
        let boxed1: Box<MyStruct, _> = Box::new_in(MyStruct { x: 10, y: 20 }, &allocator);
        let boxed2: Box<MyStruct, _> = Box::new_in(MyStruct { x: 30, y: 40 }, &allocator);

        assert_eq!(boxed1.x, 10);
        assert_eq!(boxed1.y, 20);
        assert_eq!(boxed2.x, 30);
        assert_eq!(boxed2.y, 40);

        assert_ne!(boxed1.x, boxed2.x);

        drop(boxed1);
        drop(boxed2);
        unsafe { allocator.clean() };
    }
}

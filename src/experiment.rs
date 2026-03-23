use std::{
    alloc::{Allocator, Layout},
    marker::PhantomData,
    ptr::NonNull,
};

use crate::alloc::RandomizeAllocator;

pub trait Experiment {
    type Config;
    fn prepare(config: Self::Config) -> Self;
    fn run(&mut self);
    fn clean(this: Self);
}

#[derive(Clone, Copy)]
pub struct ListConfig {
    pub len: usize,
}

#[repr(C)]
struct Node<T> {
    next: Option<NonNull<Node<T>>>,
    val: T,
}

impl<T> Node<T> {
    fn new(val: T) -> Self {
        Self { val, next: None }
    }
}

pub struct FastSlow<A: Allocator> {
    allocator: Option<RandomizeAllocator>,
    head: Option<NonNull<Node<usize>>>,
    config: ListConfig,
    _phantom: PhantomData<A>,
}

impl<A: Allocator> Drop for FastSlow<A> {
    fn drop(&mut self) {
        if let Some(allocator) = self.allocator.take() {
            unsafe { allocator.clean() };
        }
    }
}

impl<A: Allocator> FastSlow<A> {
    pub fn new(config: ListConfig) -> Self {
        Self {
            allocator: None,
            head: None,
            config,
            _phantom: PhantomData,
        }
    }

    fn build_list(&mut self) {
        let layout = Layout::new::<Node<usize>>();
        let allocator = self.allocator.as_ref().expect("allocator not initialized");
        let mut prev: Option<NonNull<Node<usize>>> = None;

        for i in 0..self.config.len {
            let node_ptr = allocator.allocate(layout).unwrap().as_ptr() as *mut Node<usize>;
            unsafe {
                node_ptr.write(Node::new(i));
                if let Some(p) = prev {
                    (*p.as_ptr()).next = Some(NonNull::new_unchecked(node_ptr));
                } else {
                    self.head = Some(NonNull::new_unchecked(node_ptr));
                }
                prev = Some(NonNull::new_unchecked(node_ptr));
            }
        }
    }

    fn find_midpoint(&self) -> Option<NonNull<Node<usize>>> {
        let mut slow = self.head?;
        let mut fast = self.head?;

        loop {
            unsafe {
                let second_step = match (*fast.as_ptr()).next {
                    None => break,
                    Some(first) => (*first.as_ptr()).next,
                };

                fast = match second_step {
                    None => break,
                    Some(ptr) => ptr,
                };
                slow = (*slow.as_ptr()).next?;
            }
        }
        Some(slow)
    }
}

impl<A: Allocator> Experiment for FastSlow<A> {
    type Config = ListConfig;

    fn prepare(config: Self::Config) -> Self {
        let mut this = Self::new(config);
        let layout = Layout::new::<Node<usize>>();
        let allocator = unsafe { RandomizeAllocator::new(layout, config.len) };
        this.allocator = Some(allocator);
        this.build_list();
        this
    }

    fn run(&mut self) {
        self.find_midpoint();
    }

    fn clean(mut this: Self) {
        if let Some(allocator) = this.allocator.take() {
            unsafe { allocator.clean() };
        }
    }
}

pub struct TwiceTraversal<A: Allocator> {
    allocator: Option<RandomizeAllocator>,
    head: Option<NonNull<Node<usize>>>,
    config: ListConfig,
    _phantom: PhantomData<A>,
}

impl<A: Allocator> Drop for TwiceTraversal<A> {
    fn drop(&mut self) {
        if let Some(allocator) = self.allocator.take() {
            unsafe { allocator.clean() };
        }
    }
}

impl<A: Allocator> TwiceTraversal<A> {
    pub fn new(config: ListConfig) -> Self {
        Self {
            allocator: None,
            head: None,
            config,
            _phantom: PhantomData,
        }
    }

    fn build_list(&mut self) {
        let layout = Layout::new::<Node<usize>>();
        let allocator = self.allocator.as_ref().expect("allocator not initialized");
        let mut prev: Option<NonNull<Node<usize>>> = None;

        for i in 0..self.config.len {
            let node_ptr = allocator.allocate(layout).unwrap().as_ptr() as *mut Node<usize>;
            unsafe {
                node_ptr.write(Node::new(i));
                if let Some(p) = prev {
                    (*p.as_ptr()).next = Some(NonNull::new_unchecked(node_ptr));
                } else {
                    self.head = Some(NonNull::new_unchecked(node_ptr));
                }
                prev = Some(NonNull::new_unchecked(node_ptr));
            }
        }
    }

    fn count_and_find_midpoint(&self) -> Option<NonNull<Node<usize>>> {
        let mut count = 0usize;

        unsafe {
            let mut c = self.head?;
            loop {
                count += 1;
                match (*c.as_ptr()).next {
                    Some(n) => c = n,
                    None => break,
                }
            }

            let mid = count / 2;
            let mut c = self.head?;
            for _ in 0..mid {
                c = (*c.as_ptr()).next?;
            }
            Some(c)
        }
    }
}

impl<A: Allocator> Experiment for TwiceTraversal<A> {
    type Config = ListConfig;

    fn prepare(config: Self::Config) -> Self {
        let mut this = Self::new(config);
        let layout = Layout::new::<Node<usize>>();
        let allocator = unsafe { RandomizeAllocator::new(layout, config.len) };
        this.allocator = Some(allocator);
        this.build_list();
        this
    }

    fn run(&mut self) {
        self.count_and_find_midpoint();
    }

    fn clean(mut this: Self) {
        if let Some(allocator) = this.allocator.take() {
            unsafe { allocator.clean() };
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;

    fn validate_midpoint<A: Allocator>(exp: &FastSlow<A>, expected_mid: usize) {
        let mid = exp.find_midpoint().expect("should find midpoint");
        unsafe {
            assert_eq!(
                (*mid.as_ptr()).val,
                expected_mid,
                "FastSlow: expected midpoint value {} but got {}",
                expected_mid,
                (*mid.as_ptr()).val
            );
        }
    }

    fn validate_midpoint_twice<A: Allocator>(exp: &TwiceTraversal<A>, expected_mid: usize) {
        let mid = exp.count_and_find_midpoint().expect("should find midpoint");
        unsafe {
            assert_eq!(
                (*mid.as_ptr()).val,
                expected_mid,
                "TwiceTraversal: expected midpoint value {} but got {}",
                expected_mid,
                (*mid.as_ptr()).val
            );
        }
    }

    #[test]
    fn test_fast_slow_finds_midpoint_512() {
        let len = 512;
        let expected_mid = len / 2 - 1;
        let mut exp = FastSlow::<std::alloc::System>::prepare(ListConfig { len });
        validate_midpoint(&exp, expected_mid);
        Experiment::clean(exp);
    }

    #[test]
    fn test_fast_slow_finds_midpoint_1() {
        let len = 1;
        let expected_mid = 0;
        let mut exp = FastSlow::<std::alloc::System>::prepare(ListConfig { len });
        validate_midpoint(&exp, expected_mid);
        Experiment::clean(exp);
    }

    #[test]
    fn test_fast_slow_finds_midpoint_2() {
        let len = 2;
        let expected_mid = 0;
        let mut exp = FastSlow::<std::alloc::System>::prepare(ListConfig { len });
        validate_midpoint(&exp, expected_mid);
        Experiment::clean(exp);
    }

    #[test]
    fn test_fast_slow_finds_midpoint_3() {
        let len = 3;
        let expected_mid = 1;
        let mut exp = FastSlow::<std::alloc::System>::prepare(ListConfig { len });
        validate_midpoint(&exp, expected_mid);
        Experiment::clean(exp);
    }

    #[test]
    fn test_fast_slow_finds_midpoint_4() {
        let len = 4;
        let expected_mid = 1;
        let mut exp = FastSlow::<std::alloc::System>::prepare(ListConfig { len });
        validate_midpoint(&exp, expected_mid);
        Experiment::clean(exp);
    }

    #[test]
    fn test_fast_slow_finds_midpoint_1000() {
        let len = 1000;
        let expected_mid = len / 2 - 1;
        let mut exp = FastSlow::<std::alloc::System>::prepare(ListConfig { len });
        validate_midpoint(&exp, expected_mid);
        Experiment::clean(exp);
    }

    #[test]
    fn test_twice_traversal_finds_midpoint_512() {
        let len = 512;
        let expected_mid = len / 2;
        let mut exp = TwiceTraversal::<std::alloc::System>::prepare(ListConfig { len });
        validate_midpoint_twice(&exp, expected_mid);
        Experiment::clean(exp);
    }

    #[test]
    fn test_twice_traversal_finds_midpoint_1() {
        let len = 1;
        let expected_mid = 0;
        let mut exp = TwiceTraversal::<std::alloc::System>::prepare(ListConfig { len });
        validate_midpoint_twice(&exp, expected_mid);
        Experiment::clean(exp);
    }

    #[test]
    fn test_twice_traversal_finds_midpoint_2() {
        let len = 2;
        let expected_mid = 1;
        let mut exp = TwiceTraversal::<std::alloc::System>::prepare(ListConfig { len });
        validate_midpoint_twice(&exp, expected_mid);
        Experiment::clean(exp);
    }

    #[test]
    fn test_twice_traversal_finds_midpoint_3() {
        let len = 3;
        let expected_mid = 1;
        let mut exp = TwiceTraversal::<std::alloc::System>::prepare(ListConfig { len });
        validate_midpoint_twice(&exp, expected_mid);
        Experiment::clean(exp);
    }

    #[test]
    fn test_twice_traversal_finds_midpoint_4() {
        let len = 4;
        let expected_mid = 2;
        let mut exp = TwiceTraversal::<std::alloc::System>::prepare(ListConfig { len });
        validate_midpoint_twice(&exp, expected_mid);
        Experiment::clean(exp);
    }

    #[test]
    fn test_twice_traversal_finds_midpoint_1000() {
        let len = 1000;
        let expected_mid = len / 2;
        let mut exp = TwiceTraversal::<std::alloc::System>::prepare(ListConfig { len });
        validate_midpoint_twice(&exp, expected_mid);
        Experiment::clean(exp);
    }

    #[test]
    fn test_both_algorithms_disagree_by_one_on_even() {
        let len = 2isize.pow(9) as usize;
        let mut fast_slow = FastSlow::<std::alloc::System>::prepare(ListConfig { len });
        let mut twice = TwiceTraversal::<std::alloc::System>::prepare(ListConfig { len });

        let mid_fs = fast_slow.find_midpoint().expect("should find midpoint");
        let mid_tt = twice
            .count_and_find_midpoint()
            .expect("should find midpoint");

        unsafe {
            let fs_val = (*mid_fs.as_ptr()).val;
            let tt_val = (*mid_tt.as_ptr()).val;
            assert_eq!(
                fs_val + 1,
                tt_val,
                "Fast-slow (n/2-1) should be one less than twice-traversal (n/2) for even len"
            );
        }

        Experiment::clean(fast_slow);
        Experiment::clean(twice);
    }

    #[test]
    fn test_both_algorithms_agree_on_odd() {
        let len = (2isize.pow(9) - 1) as usize;
        let mut fast_slow = FastSlow::<std::alloc::System>::prepare(ListConfig { len });
        let mut twice = TwiceTraversal::<std::alloc::System>::prepare(ListConfig { len });

        let mid_fs = fast_slow.find_midpoint().expect("should find midpoint");
        let mid_tt = twice
            .count_and_find_midpoint()
            .expect("should find midpoint");

        unsafe {
            assert_eq!(
                (*mid_fs.as_ptr()).val,
                (*mid_tt.as_ptr()).val,
                "Both algorithms should find same midpoint for odd len"
            );
        }

        Experiment::clean(fast_slow);
        Experiment::clean(twice);
    }
}

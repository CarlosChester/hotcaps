//! Everything the engine and the editor share.

pub mod keyboard;
pub mod keys;
pub mod mapper;
pub mod mouse;
pub mod profile;
pub mod store;
pub mod windows;

/// A small xorshift generator, shared by the random tests. Fixed seeds, no new dependency.
/// Kept out of normal builds: only the tests use it.
#[cfg(test)]
pub struct Rng(u64);
#[cfg(test)]
impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(6364136223846793005).wrapping_add(1) | 1)
    }
    fn next_u32(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 32) as u32
    }
    /// A random number in `0..n`.
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next_u32() as u64 % n as u64) as usize }
    }
    /// A random item from a slice.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

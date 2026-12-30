//! Alone in its file, because the limit is shared by the whole process.

use std::hint::black_box;

use inkberry::job::limit;

#[test]
fn the_limit_refuses() {
    let reserve = || Vec::<u8>::new().try_reserve_exact(64 << 20);
    limit::set(8 << 20);
    for _ in 0..4 {
        drop(black_box(Vec::<u8>::with_capacity(4 << 20)));
        let mut shrunk = Vec::<u8>::with_capacity(4 << 20);
        shrunk.push(1);
        shrunk.shrink_to_fit();
        assert_eq!(shrunk, [1]);
    }
    assert!(!limit::hit());
    assert!(reserve().is_err());
    assert!(limit::hit());
    limit::set(usize::MAX);
    assert!(reserve().is_ok());
}

//! Alone in its file, because the limit is shared by the whole process.

#[path = "common/site.rs"]
mod common;

use inkberry::job::limit;

use common::{World, setup};

/// With each language that is offered there are more texts, but nobody reads two at once.
#[test]
fn pages_keep_the_texts_of_one_language() {
    let world = World::new(setup());
    limit::set(2740 << 10);
    for page in ["/", "/plugins", "/settings"] {
        assert!(world.get(page).text().contains("</html>"), "{page}");
    }
    limit::set(usize::MAX);
}

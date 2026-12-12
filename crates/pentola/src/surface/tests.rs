use super::*;

/// Counting a small surface ends: a mutant that makes it loop for ever fails here within
/// a minute, in the first test binary, before the tests that would only wait for it
/// (TESTING.md T11).
#[test]
fn counting_a_tetrahedron_ends_in_time() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let m = Mesh::new(
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
        );
        tx.send(Surface::of(&m).map(|s| s.closed_manifold())).unwrap_or(());
    });
    assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(60)), Ok(Ok(true)));
}

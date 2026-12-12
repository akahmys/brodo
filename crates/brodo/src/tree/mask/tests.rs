use super::*;

#[test]
fn mask_offsets_cross_word_boundaries() {
    let mut m = Ranked::<2>::EMPTY;
    for i in [0, 63, 64, 127] {
        m.set(i);
    }
    let got: Vec<usize> = [0, 1, 63, 64, 65, 127].map(|i| m.count_before(i)).to_vec();
    assert_eq!(got, vec![0, 1, 1, 2, 3, 3]);
    assert_eq!(m.count(), 4);
    m.clear(63);
    assert_eq!(m.count_before(127), 2);
}

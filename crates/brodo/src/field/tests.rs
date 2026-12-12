use super::*;
use crate::tree::TileLevel;

/// Each value type is the code and name docs/formats.md §1.1 gives it, and a field of
/// it the variant of `AnyField` of its name.
#[test]
fn each_value_type_is_its_code_and_name_and_its_field_its_variant() {
    let t = Topology::new();
    let fields: [(AnyField, ValueType, u32, &str); 6] = [
        (Field::new(&t, 0.0_f32).into(), f32::VALUE_TYPE, 1, "f32"),
        (Field::new(&t, 0.0_f64).into(), f64::VALUE_TYPE, 2, "f64"),
        (Field::new(&t, 0_u8).into(), u8::VALUE_TYPE, 3, "u8"),
        (Field::new(&t, 0_u32).into(), u32::VALUE_TYPE, 4, "u32"),
        (Field::new(&t, [0.0_f32; 3]).into(), <[f32; 3]>::VALUE_TYPE, 5, "[f32; 3]"),
        (Field::new(&t, [0.0_f64; 3]).into(), <[f64; 3]>::VALUE_TYPE, 6, "[f64; 3]"),
    ];
    for (field, ty, code, name) in fields {
        assert_eq!(field.value_type(), ty);
        assert_eq!((ty.code(), ty.name(), ty.to_string()), (code, name, name.to_owned()));
        assert_eq!(ValueType::from_code(code), Some(ty));
    }
    assert_eq!([0, 7, u32::MAX].map(ValueType::from_code), [None; 3]);
}

/// A field is taken back from an `AnyField` holding its type, and an `AnyField` of
/// another type is given back unchanged.
#[test]
fn a_field_is_taken_from_an_any_field_of_its_type_only() {
    let t = Topology::new();
    let mut f = Field::new(&t, 2.5_f32);
    f.set_background(-1.0);
    let back = Field::<f32>::try_from(AnyField::from(f)).unwrap();
    assert_eq!(back.background().to_bits(), (-1.0_f32).to_bits());
    let refused = Field::<f64>::try_from(AnyField::from(back)).unwrap_err();
    assert_eq!(refused.value_type(), ValueType::F32);
    assert!(Field::<[f32; 3]>::try_from(AnyField::from(Field::new(&t, 0_u8))).is_err());
    let wide = AnyField::from(Field::new(&t, [1.0_f64; 3]));
    assert_eq!(Field::<[f64; 3]>::try_from(wide).ok().map(|f| f.background()), Some([1.0; 3]));
}

/// Every value type compares by bits: equal values agree, a zero's sign and a NaN's
/// payload are told apart, and so is any other difference, in each component.
#[test]
fn every_value_type_compares_by_bits() {
    assert!(1.5_f32.same_bits(&1.5) && !0.0_f32.same_bits(&-0.0) && !1.0_f32.same_bits(&2.0));
    assert!(1.5_f64.same_bits(&1.5) && !0.0_f64.same_bits(&-0.0) && !1.0_f64.same_bits(&2.0));
    assert!(f64::NAN.same_bits(&f64::NAN) && !f64::NAN.same_bits(&-f64::NAN));
    assert!(7_u8.same_bits(&7) && !7_u8.same_bits(&8));
    assert!(7_u32.same_bits(&7) && !7_u32.same_bits(&8));
    assert!([1.0_f32, 2.0, 3.0].same_bits(&[1.0, 2.0, 3.0]));
    assert!(![1.0_f32, 2.0, 3.0].same_bits(&[1.0, 2.0, -3.0]));
    assert!([1.0_f64, 2.0, 3.0].same_bits(&[1.0, 2.0, 3.0]));
    assert!(![1.0_f64, 2.0, 3.0].same_bits(&[-1.0, 2.0, 3.0]));
}

/// A new background is read outside the tree, and the leaves' and tiles' values,
/// those equal to the old background among them, are unchanged.
#[test]
fn a_new_background_leaves_the_leaves_and_tiles_as_they_were() {
    let t0 = Topology::new();
    let mut e = t0.edit();
    e.activate([0, 0, 0]).unwrap();
    e.add_tile(TileLevel::Lower, [8, 0, 0]).unwrap();
    let (t, _) = e.commit().unwrap();
    let mut f = Field::new(&t, 0.0_f32);
    f.leaf_mut(&t, LeafNumber(0)).unwrap()[1] = 3.0;
    f.set_background(-7.0);
    let at = |v| f.value_at(&t, v).map(f32::to_bits);
    assert_eq!(f.background().to_bits(), (-7.0_f32).to_bits());
    assert_eq!(at([-1, 0, 0]), Ok((-7.0_f32).to_bits()));
    assert_eq!(at([0, 0, 0]), Ok(0.0_f32.to_bits()));
    assert_eq!(at([1, 0, 0]), Ok(3.0_f32.to_bits()));
    assert_eq!(at([9, 0, 0]), Ok(0.0_f32.to_bits()));
    let leaf = LeafNumber::new(0);
    assert_eq!(f.leaf(&t, leaf).map(|l| l[1].to_bits()), Ok(3.0_f32.to_bits()));
    assert_eq!(f.tile(&t, TileNumber::new(0)).map(f32::to_bits), Ok(0.0_f32.to_bits()));
    assert_eq!(f.leaf(&t, LeafNumber::new(1)).map(|_| ()), Err(FieldError::UnknownLeaf(1)));
    assert_eq!(f.tile(&t, TileNumber::new(1)), Err(FieldError::UnknownTile(1)));
}

#[test]
fn a_root_tile_split_passes_its_value_to_every_part() {
    let t0 = Topology::new();
    let mut e = t0.edit();
    e.add_tile(TileLevel::Root, [0, 0, 0]).unwrap();
    let (t1, _) = e.commit().unwrap();
    let mut f = Field::new(&t1, 0.0_f32);
    f.set_tile(&t1, TileNumber(0), 5.0).unwrap();
    let mut e = t1.edit();
    e.split_tile([300, 4000, 17]).unwrap();
    let (t2, r) = e.commit().unwrap();
    let g = f.remap(&r, &uniform).unwrap();
    assert_eq!(t2.tile_count(), 32767 + 4095);
    for n in t2.tile_numbers() {
        assert_eq!(g.tile(&t2, n).unwrap().to_bits(), 5.0_f32.to_bits());
    }
    let leaf = g.leaf(&t2, LeafNumber(0)).unwrap();
    assert!(leaf.iter().all(|v| v.to_bits() == 5.0_f32.to_bits()));
    assert_eq!(g.value_at(&t2, [-1, 0, 0]).map(f32::to_bits), Ok(0.0_f32.to_bits()));
}

/// The voxel-weighted mean, exact here: values and counts are small integers.
fn mean(values: &[(f64, u32)]) -> Option<f64> {
    let n: f64 = values.iter().map(|(_, c)| f64::from(*c)).sum();
    Some(values.iter().map(|(v, c)| v * f64::from(*c)).sum::<f64>() / n)
}

#[test]
fn a_merge_weighs_each_value_by_its_voxels() {
    let t0 = Topology::new();
    let mut e = t0.edit();
    for i in 0..4096 {
        let r = [i % 16 * 8, i / 16 % 16 * 8, i / 256 * 8];
        if i == 0 { e.activate(r).map(|_| ()) } else { e.add_tile(TileLevel::Lower, r) }.unwrap();
    }
    let (t1, _) = e.commit().unwrap();
    let mut f = Field::new(&t1, 0.0_f64);
    for n in t1.tile_numbers().collect::<Vec<_>>() {
        f.set_tile(&t1, n, 2.0).unwrap();
    }
    let leaf = t1.leaf_numbers().next().unwrap();
    f.leaf_mut(&t1, leaf).unwrap().fill(4.0);
    let mut e = t1.edit();
    e.merge(TileLevel::Upper, [0, 0, 0]).unwrap();
    let (t2, r) = e.commit().unwrap();
    let g = f.remap(&r, &mean).unwrap();
    // 4095 tiles of 512 voxels at 2 and one leaf of 512 at 4: 2 + 2 / 4096. Weighing
    // each tile as one value would give 10 238 / 4607 instead.
    let n = t2.tile_numbers().next().unwrap();
    assert_eq!(g.tile(&t2, n).map(f64::to_bits), Ok((2.0 + 2.0 / 4096.0_f64).to_bits()));
    let refused = f.remap(&r, &uniform);
    assert_eq!(refused.map(|_| ()), Err(FieldError::MergeRefused(0)));
}

#[test]
fn regions_activated_in_the_merging_commit_count_as_the_background() {
    let t0 = Topology::new();
    let mut e = t0.edit();
    for i in 0..2048 {
        e.add_tile(TileLevel::Lower, [i % 16 * 8, i / 16 % 16 * 8, i / 256 * 8]).unwrap();
    }
    let (t1, _) = e.commit().unwrap();
    let mut f = Field::new(&t1, 3.0_f32);
    let mut e = t1.edit();
    for i in 2048..4096 {
        e.activate([i % 16 * 8, i / 16 % 16 * 8, i / 256 * 8]).unwrap();
    }
    e.merge(TileLevel::Upper, [0, 0, 0]).unwrap();
    let (t2, r) = e.commit().unwrap();
    let TileSource::Merged(range) = r.tile_sources()[0] else { panic!("merged") };
    assert_eq!(r.parts(range).last(), Some(&Part::Background(2048)));
    let g = f.remap(&r, &uniform).unwrap();
    assert_eq!(g.value_at(&t2, [100, 100, 100]).map(f32::to_bits), Ok(3.0_f32.to_bits()));
    let n = t1.tile_numbers().next().unwrap();
    f.set_tile(&t1, n, 1.0).unwrap();
    assert_eq!(f.remap(&r, &uniform).map(|_| ()), Err(FieldError::MergeRefused(0)));
}

#[test]
fn a_stale_field_is_refused_everywhere() {
    let t0 = Topology::new();
    let mut e = t0.edit();
    e.activate([0, 0, 0]).unwrap();
    e.add_tile(TileLevel::Lower, [8, 0, 0]).unwrap();
    let (t1, _) = e.commit().unwrap();
    let mut f = Field::new(&t1, 1_u8);
    let (t2, r) = t1.edit().commit().unwrap();
    let stale = Err(FieldError::StaleField);
    assert_eq!(f.leaf(&t2, LeafNumber(0)).map(|_| ()), stale);
    assert_eq!(f.tile(&t2, TileNumber(0)).map(|_| ()), stale);
    assert_eq!(f.value_at(&t2, [0, 0, 0]).map(|_| ()), stale);
    assert_eq!(f.set_tile(&t2, TileNumber(0), 2), stale);
    assert_eq!(f.leaf_mut(&t2, LeafNumber(0)).map(|_| ()), stale);
    let g = f.remap(&r, &uniform).unwrap();
    assert_eq!(g.remap(&r, &uniform).map(|_| ()), stale, "a remap applies once");
    assert_eq!(g.value_at(&t2, [0, 0, 0]), Ok(1));
    assert_eq!(f.value_at(&t1, [0, 0, 0]), Ok(1), "the old pair still works");
}

#[test]
fn a_voxel_finds_its_place_in_its_leaf() {
    let t0 = Topology::new();
    let mut e = t0.edit();
    e.activate([-1, 2, 3]).unwrap();
    let (t, _) = e.commit().unwrap();
    let mut f = Field::new(&t, 0_u32);
    for (i, v) in f.leaf_mut(&t, LeafNumber(0)).unwrap().iter_mut().enumerate() {
        *v = u32::try_from(i).unwrap();
    }
    // [-1, 2, 3] is at (7, 2, 3) within the leaf whose origin is [-8, 0, 0].
    assert_eq!(f.value_at(&t, [-1, 2, 3]), Ok(7 + 8 * 2 + 64 * 3));
    assert_eq!(f.leaf(&t, LeafNumber(1)).map(|_| ()), Err(FieldError::UnknownLeaf(1)));
}

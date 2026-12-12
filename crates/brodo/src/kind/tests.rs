use super::*;

#[test]
fn each_kind_is_told_by_its_magic_number_and_no_other_bytes_are() {
    let cases: [(&[u8], Option<FileKind>); 9] = [
        (b"BRDG\x02\0\0\0", Some(FileKind::Grid)),
        (b"BRDC", Some(FileKind::Cache)),
        (b"BRDAxyz", Some(FileKind::Archive)),
        (&[0x20, 0x42, 0x44, 0x56, 0, 0, 0, 0], Some(FileKind::Vdb)),
        (&[0x20, 0x42, 0x44, 0x56, 0, 0, 0, 1], None),
        (&[0x20, 0x42, 0x44, 0x56], None),
        (b"BRD", None),
        (b"BRDX\0\0\0\0", None),
        (b"", None),
    ];
    for (head, kind) in cases {
        assert_eq!(FileKind::of(head), kind, "{head:?}");
    }
}

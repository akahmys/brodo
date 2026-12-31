use std::path::PathBuf;

use brodo::slice::Axis;

use super::*;

/// Two slices are equal where each part is, a range's values bit for bit.
#[test]
fn a_slice_equals_one_of_the_same_parts() {
    let output = Output::new(PathBuf::from("o.png"), false);
    let d = Slice {
        component: Some(Component::Z),
        range: Some([0.0, 1.0]),
        region: Some([[0, 0], [1, 1]]),
        ..Slice::new(Input::new(PathBuf::from("f")), Axis::Z, 3, output.clone())
    };
    assert_eq!(d, d.clone());
    for other in [
        Slice { input: Input::new(PathBuf::from("g")), ..d.clone() },
        Slice { grid: Some("g".to_owned()), ..d.clone() },
        Slice { axis: Axis::X, ..d.clone() },
        Slice { at: 4, ..d.clone() },
        Slice { output: Output::new(PathBuf::from("o.png"), true), ..d.clone() },
        Slice { component: Some(Component::X), ..d.clone() },
        Slice { range: Some([-0.0, 1.0]), ..d.clone() },
        Slice { range: None, ..d.clone() },
        Slice { region: Some([[0, 0], [1, 2]]), ..d.clone() },
    ] {
        assert_ne!(d, other);
    }
}

/// Each option of `OPTIONS` is taken by the commands it names, its value read, and
/// refused given twice; by another command it is refused as not an option. An option a
/// table names and `set` does not would be refused as not an option.
#[test]
fn every_option_is_taken_by_its_commands_and_no_other() {
    for command in COMMANDS {
        for opt in &OPTIONS {
            let once: Vec<&str> = [opt.name].into_iter().chain(opt.example).collect();
            let words = |times: usize| {
                let mut words = vec!["f"];
                (0..times).for_each(|_| words.extend(&once));
                words.into_iter().map(OsString::from).collect::<Vec<_>>()
            };
            let given = options(words(1).into_iter(), command);
            let twice = options(words(2).into_iter(), command);
            let name = opt.name.to_owned();
            if opt.commands.contains(&command) {
                assert!(given.is_ok(), "{command} {}: {:?}", opt.name, given.err());
                assert!(
                    matches!(&twice, Err(MestoloError::Repeated(n)) if *n == name),
                    "{command} {}: {:?}",
                    opt.name,
                    twice.err()
                );
            } else {
                assert!(
                    matches!(&given, Err(MestoloError::UnknownOption(n)) if *n == name),
                    "{command} {}: {:?}",
                    opt.name,
                    given.err()
                );
            }
        }
    }
}

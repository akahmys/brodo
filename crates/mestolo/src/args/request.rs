//! The commands a command line gives, each with its input file, its output and its options.

use std::path::PathBuf;

use brodo::archive::Encoding;
use brodo::slice::Axis;

/// The most a file may hold, and make when read, where `--limit` is not given: 4 GiB.
pub const DEFAULT_LIMIT: u64 = 4 << 30;

/// The file read, and the limit it is read under.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Input {
    /// Its path.
    pub path: PathBuf,
    /// The most it may hold, and the most reading it may make, in bytes.
    pub limit: u64,
}

impl Input {
    /// The file at `path`, read under the default limit.
    pub fn new(path: PathBuf) -> Self {
        Self { path, limit: DEFAULT_LIMIT }
    }
}

/// The file written, and whether one already there is replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Output {
    /// Its path.
    pub path: PathBuf,
    /// Whether a file already at `path` is replaced rather than refused.
    pub force: bool,
}

impl Output {
    /// The file at `path`, one already there replaced if `force`; `-` is standard output.
    pub fn new(path: PathBuf, force: bool) -> Self {
        Self { path, force }
    }

    /// Whether the output is standard output, its path `-`; a file named `-` is `./-`.
    pub fn is_standard(&self) -> bool {
        self.path.as_os_str() == "-"
    }
}

/// `info`: what a file holds.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Info {
    /// The file read.
    pub input: Input,
}

impl Info {
    /// What `input` holds.
    pub fn new(input: Input) -> Self {
        Self { input }
    }
}

/// `slice`: a plane of a grid drawn as PNG, and what is drawn into it beyond the plane: a
/// component of a vector grid, a range of the sequential colour map, and a region of the
/// plane; each, where not given, as `slice` draws without it.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Slice {
    /// The file read.
    pub input: Input,
    /// The grid's name, where the file holds more than one.
    pub grid: Option<String>,
    /// The axis the slice is perpendicular to.
    pub axis: Axis,
    /// The slice's voxel coordinate along it.
    pub at: i32,
    /// The PNG written.
    pub output: Output,
    /// The component of a vector grid drawn, by `--component`; a scalar grid takes none.
    pub component: Option<Component>,
    /// The values drawn darkest and lightest by the sequential map, whatever the grid, a
    /// level set's included, by `--range`: finite, the first below the second.
    pub range: Option<[f64; 2]>,
    /// The least and greatest of the plane's two other coordinates drawn, u and v as
    /// `brodo::slice::Slice` names them, inclusive, by `--region`; with none, the grid's
    /// bounds.
    pub region: Option<[[i32; 2]; 2]>,
}

impl Slice {
    /// The plane perpendicular to `axis` at `at` of `input`'s only grid, drawn at `output`
    /// with no option.
    pub fn new(input: Input, axis: Axis, at: i32, output: Output) -> Self {
        Self { input, grid: None, axis, at, output, component: None, range: None, region: None }
    }
}

/// Equal where each part is, a range's values compared bit for bit, so that equality is
/// an equivalence.
impl PartialEq for Slice {
    fn eq(&self, other: &Self) -> bool {
        let bits = |r: Option<[f64; 2]>| r.map(|r| r.map(f64::to_bits));
        self.input == other.input
            && self.grid == other.grid
            && self.axis == other.axis
            && self.at == other.at
            && self.output == other.output
            && self.component == other.component
            && bits(self.range) == bits(other.range)
            && self.region == other.region
    }
}

impl Eq for Slice {}

/// `convert`: a file's grids written in another format.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Convert {
    /// The file read.
    pub input: Input,
    /// The grid's name: the one grid converted.
    pub grid: Option<String>,
    /// The format written, by `--as`; with none, by the output's name, `.vdb` or `.vtu`.
    pub format: Option<Format>,
    /// The file written.
    pub output: Output,
    /// Whether the grids the format cannot hold are left out, and named, rather than all
    /// refused; given by `--skip-unsupported`.
    pub skip_unsupported: bool,
    /// How an archive written stores the leaf values of its grids of a floating value
    /// type, given by `--encoding`; a grid of another type, and an entry of bytes, is
    /// stored exact whatever it is. `Exact` where `--encoding` is not given.
    pub encoding: Encoding,
    /// The format version of a cache file or an archive written, given by
    /// `--format-version`; 3 where it is not given.
    pub format_version: FormatVersion,
}

impl Convert {
    /// Every grid of `input` written at `output`, in the format its name ends in, no grid
    /// left out, an archive's values stored exact.
    pub fn new(input: Input, output: Output) -> Self {
        Self {
            input,
            grid: None,
            format: None,
            output,
            skip_unsupported: false,
            encoding: Encoding::Exact,
            format_version: FormatVersion::Three,
        }
    }
}

/// The component of a vector grid `slice` draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Component {
    /// The first.
    X,
    /// The second.
    Y,
    /// The third.
    Z,
    /// The vector's length.
    Magnitude,
}

/// The format version of a cache file or an archive `convert` writes (docs/formats.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum FormatVersion {
    /// Version 2, its directory first, for a reader of brodo before 3.0.0.
    Two,
    /// Version 3, its directory last.
    #[default]
    Three,
}

/// The format `convert` writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Format {
    /// An OpenVDB file, of every grid or the one named.
    Vdb,
    /// An ASCII `.vtu` of one grid.
    Vtu,
    /// brodo's cache profile.
    Cache,
    /// brodo's archive profile.
    Archive,
}

/// What to do.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Command {
    /// Write the usage.
    Help,
    /// Write the usage of the command named, one `parse` knows: given by `help <command>`,
    /// or by `-h` or `--help` among a command's arguments before `--`.
    HelpOn(String),
    /// Write mestolo's version, given by `--version` or `-V`.
    Version,
    /// Write what a file holds.
    Info(Info),
    /// Draw a slice of a grid as PNG.
    Slice(Slice),
    /// Write a file's grids as `.vdb`, a cache file or an archive, or one as `.vtu`.
    Convert(Convert),
}

//! The 3D model read from the core namespace's elements: where each may stand, its
//! objects, meshes and components, and the build's items placed into one mesh.

use super::*;

/// Where each element of the core namespace may stand: its parents, "" for the root.
const PLACES: [(&str, &[&str]); 16] = [
    ("model", &[""]),
    ("metadata", &["model", "metadatagroup"]),
    ("metadatagroup", &["object", "item"]),
    ("resources", &["model"]),
    ("basematerials", &["resources"]),
    ("base", &["basematerials"]),
    ("object", &["resources"]),
    ("mesh", &["object"]),
    ("vertices", &["mesh"]),
    ("vertex", &["vertices"]),
    ("triangles", &["mesh"]),
    ("triangle", &["triangles"]),
    ("components", &["object"]),
    ("component", &["components"]),
    ("build", &["model"]),
    ("item", &["build"]),
];

/// A 3 × 4 affine matrix, m00 m01 m02 m10 m11 m12 m20 m21 m22 m30 m31 m32, applied to a
/// row vector on its left.
type Transform = [f64; 12];

const IDENTITY: Transform = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];

fn apply(m: &Transform, p: [f64; 3]) -> [f64; 3] {
    let [a, b, c, d, e, f, g, h, i, x, y, z] = *m;
    [
        p[0] * a + p[1] * d + p[2] * g + x,
        p[0] * b + p[1] * e + p[2] * h + y,
        p[0] * c + p[1] * f + p[2] * i + z,
    ]
}

/// `first` then `second`: a point moved by `first`, then by `second`.
fn then(first: &Transform, second: &Transform) -> Transform {
    let [a, b, c, d, e, f, g, h, i, x, y, z] = *first;
    let rows = [[a, b, c], [d, e, f], [g, h, i]].map(|r| apply(second, r));
    let shift = [second[9], second[10], second[11]];
    let moved = |r: [f64; 3]| [r[0] - shift[0], r[1] - shift[1], r[2] - shift[2]];
    let [r0, r1, r2] = rows.map(moved);
    let t = apply(second, [x, y, z]);
    [r0[0], r0[1], r0[2], r1[0], r1[1], r1[2], r2[0], r2[1], r2[2], t[0], t[1], t[2]]
}

fn turns_inside_out(m: &Transform) -> bool {
    let [a, b, c, d, e, f, g, h, i, ..] = *m;
    a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g) < 0.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Model,
    Support,
    Surface,
    Other,
}

#[derive(Debug, Default)]
enum Body {
    #[default]
    None,
    Mesh(Vec<[f64; 3]>, Vec<[u32; 3]>),
    Components(Vec<(usize, Transform)>),
}

#[derive(Debug)]
struct Object {
    kind: Kind,
    body: Body,
    /// Its group's name: its `name`, or its `id` as written when it has none.
    group: String,
}

/// Two counts of vertices, triangles and placements, added without overflow.
fn add(a: [u64; 3], b: [u64; 3]) -> [u64; 3] {
    let ([a0, a1, a2], [b0, b1, b2]) = (a, b);
    [a0.saturating_add(b0), a1.saturating_add(b1), a2.saturating_add(b2)]
}

/// The model part as it is read.
pub(super) struct Reading {
    limits: Limits,
    path: Vec<&'static str>,
    objects: Vec<Object>,
    ids: BTreeMap<u64, usize>,
    items: Vec<(usize, Transform)>,
    unit: String,
    stored: [u64; 2],
    /// Whether the model's `resources` and its `build` were met, each once at most.
    met: [bool; 2],
}

fn number(attrs: &[(String, String)], key: &str, at: u64) -> Result<f64, ReadError> {
    attr(attrs, key)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|x| x.is_finite())
        .ok_or(ReadError::Model { at, reason: "a coordinate missing or not a finite number" })
}

fn transform(attrs: &[(String, String)], at: u64) -> Result<Transform, ReadError> {
    let Some(text) = attr(attrs, "transform") else { return Ok(IDENTITY) };
    let bad = || ReadError::Model { at, reason: "a transform that is not 12 finite numbers" };
    let mut m = IDENTITY;
    let mut words = text.split_ascii_whitespace();
    for x in &mut m {
        *x = words
            .next()
            .and_then(|w| w.parse::<f64>().ok())
            .filter(|x| x.is_finite())
            .ok_or_else(bad)?;
    }
    if words.next().is_some() {
        return Err(bad());
    }
    Ok(m)
}

impl Reading {
    pub(super) fn new(limits: &Limits) -> Self {
        Reading {
            limits: limits.clone(),
            path: Vec::new(),
            objects: Vec::new(),
            ids: BTreeMap::new(),
            items: Vec::new(),
            met: [false; 2],
            unit: String::from("millimeter"),
            stored: [0, 0],
        }
    }

    pub(super) fn visit(&mut self, node: Node<'_>) -> Result<(), ReadError> {
        match node {
            Node::Open { name, attrs, at } => self.open(name, attrs, at),
            Node::Close { at } => self.close(at),
        }
    }

    /// The object being read, whose body is now `body` if it has none yet.
    fn body(&mut self, body: Body, at: u64) -> Result<(), ReadError> {
        let object = self.objects.last_mut().ok_or(ReadError::Model { at, reason: "no object" })?;
        if !matches!(object.body, Body::None) {
            return Err(ReadError::Model { at, reason: "an object with a mesh and components" });
        }
        object.body = body;
        Ok(())
    }

    /// The object named by an `objectid`, which must be defined before, and the id.
    fn named(&self, attrs: &[(String, String)], at: u64) -> Result<(usize, u64), ReadError> {
        let id: u64 = attr(attrs, "objectid")
            .and_then(|v| v.trim().parse().ok())
            .ok_or(ReadError::Model { at, reason: "an object id missing or not a number" })?;
        let object = self.ids.get(&id).copied().ok_or(ReadError::NoObject { at, id })?;
        Ok((object, id))
    }

    fn open(&mut self, name: &str, attrs: &[(String, String)], at: u64) -> Result<(), ReadError> {
        let parent = self.path.last().copied().unwrap_or("");
        let (place, parents) = PLACES
            .iter()
            .find(|(n, _)| *n == name)
            .ok_or_else(|| ReadError::UnknownElement { at, name: name.to_owned() })?;
        if !parents.contains(&parent) {
            return Err(ReadError::Model { at, reason: "an element where the format puts none" });
        }
        self.path.push(place);
        if let Some(k) = ["resources", "build"].iter().position(|n| n == place) {
            let met = self.met.get_mut(k).ok_or(ReadError::Model { at, reason: "a model" })?;
            if *met {
                return Err(ReadError::Model { at, reason: "a second resources or build" });
            }
            *met = true;
        }
        match *place {
            "model" => self.model(attrs, at),
            "object" => self.object(attrs, at),
            "mesh" => self.body(Body::Mesh(Vec::new(), Vec::new()), at),
            "components" => self.body(Body::Components(Vec::new()), at),
            "vertex" => self.vertex(attrs, at),
            "triangle" => self.triangle(attrs, at),
            "component" => {
                let (named, id) = self.named(attrs, at)?;
                // An object's id is known from its element's start, so its own components
                // could name it: it is not defined before them, and expanding it would
                // never end.
                if named + 1 == self.objects.len() {
                    return Err(ReadError::NoObject { at, id });
                }
                let child = (named, transform(attrs, at)?);
                if let Some(Object { body: Body::Components(c), .. }) = self.objects.last_mut() {
                    c.push(child);
                }
                Ok(())
            }
            "item" => {
                let item = (self.named(attrs, at)?.0, transform(attrs, at)?);
                self.items.push(item);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn close(&mut self, at: u64) -> Result<(), ReadError> {
        let closed = self.path.pop();
        if closed == Some("object")
            && self.objects.last().is_some_and(|o| matches!(o.body, Body::None))
        {
            return Err(ReadError::Model {
                at,
                reason: "an object with neither mesh nor components",
            });
        }
        Ok(())
    }

    fn model(&mut self, attrs: &[(String, String)], at: u64) -> Result<(), ReadError> {
        if let Some(required) = attr(attrs, "requiredextensions").filter(|r| !r.trim().is_empty()) {
            return Err(ReadError::RequiredExtension(required.trim().to_owned()));
        }
        if let Some(unit) = attr(attrs, "unit") {
            if !UNITS.contains(&unit) {
                return Err(ReadError::Model { at, reason: "a unit the format does not name" });
            }
            unit.clone_into(&mut self.unit);
        }
        Ok(())
    }

    fn object(&mut self, attrs: &[(String, String)], at: u64) -> Result<(), ReadError> {
        let written = attr(attrs, "id").unwrap_or("");
        let id: u64 = Some(written)
            .and_then(|v| v.trim().parse().ok())
            .ok_or(ReadError::Model { at, reason: "an object id missing or not a number" })?;
        let kind = match attr(attrs, "type").unwrap_or("model") {
            "model" => Kind::Model,
            "support" | "solidsupport" => Kind::Support,
            "surface" => Kind::Surface,
            "other" => Kind::Other,
            _ => {
                return Err(ReadError::Model {
                    at,
                    reason: "an object type the format does not name",
                });
            }
        };
        if self.ids.insert(id, self.objects.len()).is_some() {
            return Err(ReadError::Model { at, reason: "two objects of one id" });
        }
        let group = attr(attrs, "name").filter(|n| !n.is_empty()).unwrap_or(written).to_owned();
        self.objects.push(Object { kind, body: Body::None, group });
        Ok(())
    }

    fn vertex(&mut self, attrs: &[(String, String)], at: u64) -> Result<(), ReadError> {
        let p = [number(attrs, "x", at)?, number(attrs, "y", at)?, number(attrs, "z", at)?];
        self.stored[0] += 1;
        if self.stored[0] > self.limits.vertices {
            return Err(ReadError::TooLarge { what: "vertices", limit: self.limits.vertices });
        }
        if let Some(Object { body: Body::Mesh(v, _), .. }) = self.objects.last_mut() {
            v.push(p);
        }
        Ok(())
    }

    fn triangle(&mut self, attrs: &[(String, String)], at: u64) -> Result<(), ReadError> {
        let index = |key| {
            attr(attrs, key)
                .and_then(|v| v.trim().parse::<u32>().ok())
                .ok_or(ReadError::Model { at, reason: "a vertex index missing or not a number" })
        };
        let t = [index("v1")?, index("v2")?, index("v3")?];
        self.stored[1] += 1;
        if self.stored[1] > self.limits.triangles {
            return Err(ReadError::TooLarge { what: "triangles", limit: self.limits.triangles });
        }
        if let Some(Object { body: Body::Mesh(v, triangles), .. }) = self.objects.last_mut() {
            let n = u32::try_from(v.len()).unwrap_or(u32::MAX);
            if t.iter().any(|i| *i >= n) {
                return Err(ReadError::Model {
                    at,
                    reason: "a triangle naming a vertex the mesh lacks",
                });
            }
            triangles.push(t);
        }
        Ok(())
    }

    /// What each object adds once placed, in vertices, triangles and placements, counted
    /// in order, since a component names an object defined before it.
    fn sizes(&self) -> Vec<[u64; 3]> {
        let mut sizes: Vec<[u64; 3]> = Vec::with_capacity(self.objects.len());
        for o in &self.objects {
            let size = match (&o.kind, &o.body) {
                (Kind::Support, _) | (_, Body::None) => [0, 0, 1],
                (_, Body::Mesh(v, t)) => {
                    [v.len(), t.len(), 1].map(|n| u64::try_from(n).unwrap_or(u64::MAX))
                }
                (_, Body::Components(c)) => c.iter().fold([0_u64, 0, 1], |s, (i, _)| {
                    add(s, sizes.get(*i).copied().unwrap_or([0; 3]))
                }),
            };
            sizes.push(size);
        }
        sizes
    }

    /// The mesh of every item of the build, placed.
    pub(super) fn build(self) -> Result<Mesh, ReadError> {
        if self.met != [true; 2] {
            return Err(ReadError::Model {
                at: 0,
                reason: "a model without its resources or build",
            });
        }
        let sizes = self.sizes();
        let total = self
            .items
            .iter()
            .fold([0_u64; 3], |s, (i, _)| add(s, sizes.get(*i).copied().unwrap_or([0; 3])));
        let limits = self.limits;
        if total[0] > limits.vertices {
            return Err(ReadError::TooLarge { what: "vertices", limit: limits.vertices });
        }
        // A placement counts against the triangles too, so that components that add no
        // triangle cannot make the expansion endless in all but name.
        if total[1] > limits.triangles || total[2] > limits.triangles {
            return Err(ReadError::TooLarge { what: "triangles", limit: limits.triangles });
        }
        let mut mesh = Mesh { unit: Some(self.unit.clone()), ..Mesh::default() };
        let mut grouping = Grouping::default();
        // Each object's group id, once looked up: an object placed many times looks up its
        // name once.
        let mut ids: Vec<Option<u32>> = vec![None; self.objects.len()];
        let mut stack: Vec<(usize, Transform)> = self.items.iter().rev().copied().collect();
        while let Some((i, m)) = stack.pop() {
            let Some(object) = self.objects.get(i) else { continue };
            match (&object.kind, &object.body) {
                (Kind::Support, _) | (_, Body::None) => {}
                (Kind::Surface | Kind::Other, _) => {
                    return Err(ReadError::Model {
                        at: 0,
                        reason: "a surface or other object in the build",
                    });
                }
                (Kind::Model, Body::Mesh(v, t)) => {
                    place(&mut mesh, v, t, &m)?;
                    if let Some(known) = ids.get_mut(i)
                        && !t.is_empty()
                    {
                        let id = *known.get_or_insert_with(|| grouping.id(&object.group));
                        grouping.take_id(id, t.len());
                    }
                }
                (Kind::Model, Body::Components(c)) => {
                    stack.extend(c.iter().rev().map(|(child, cm)| (*child, then(cm, &m))));
                }
            }
        }
        grouping.into(&mut mesh);
        Ok(mesh)
    }
}

/// An object's mesh, moved by `m`, added to `mesh`; turned over where `m` turns space
/// inside out.
fn place(mesh: &mut Mesh, v: &[[f64; 3]], t: &[[u32; 3]], m: &Transform) -> Result<(), ReadError> {
    let base = u32::try_from(mesh.vertices.len())
        .map_err(|_| ReadError::TooLarge { what: "vertices", limit: u64::from(u32::MAX) })?;
    for p in v {
        let q = apply(m, *p);
        if !q.iter().all(|c| c.is_finite()) {
            return Err(ReadError::Model {
                at: 0,
                reason: "a vertex a transform moves beyond f64",
            });
        }
        mesh.vertices.push(q);
    }
    let flip = turns_inside_out(m);
    let too_many = || ReadError::TooLarge { what: "vertices", limit: u64::from(u32::MAX) };
    for [a, b, c] in t {
        let at = |i: &u32| base.checked_add(*i).ok_or_else(too_many);
        let [a, b, c] = [at(a)?, at(b)?, at(c)?];
        mesh.triangles.push(if flip { [a, c, b] } else { [a, b, c] });
    }
    Ok(())
}
